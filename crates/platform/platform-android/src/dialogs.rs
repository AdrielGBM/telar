//! File dialogs on Android: the system document picker, opened from the app's `dev.telar.TelarActivity` and answered back through it.
//!
//! A `NativeActivity` never hears what an activity it started answers, so the app's activity is `TelarActivity`, a subclass that hands each answer to [`answered`]. An app whose activity is a plain `NativeActivity` gets no file dialogs: the service stays uninstalled, and every request answers as a cancel.

use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use android_activity::AndroidApp;
use jni::errors::{Error, LogErrorAndDefault, Result};
use jni::objects::{JByteArray, JClass, JObject, JObjectArray, JString, JValue};
use jni::refs::Global;
use jni::sys::jint;
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str, native_method};
use services_core::{FileDialog, FileDialogs, PickedFile, PickedSource, Reply};

use crate::dialog_requests::{Waiting, error_kind, filter_extensions, save_extension};
use crate::intent::{string_of, with_activity};

/// The activity class that answers the picker, by its Java name.
const ACTIVITY_CLASS: &str = "dev.telar.TelarActivity";

/// The type a saved document is created with when its extension names none the system knows.
const UNKNOWN_MIME_TYPE: &str = "application/octet-stream";

// `answered` is a static Java method with nowhere to carry state, so the requests it answers wait here.
static WAITING: Mutex<Waiting<Asked>> = Mutex::new(Waiting::new());

fn waiting() -> MutexGuard<'static, Waiting<Asked>> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

// The macro's one-time ABI check calls `AtomicBool::fetch_update`, which this toolchain deprecates.
#[allow(deprecated)]
const ANSWERED: NativeMethod = native_method! {
    static fn answered(code: jint, uris: JString[]),
    error_policy = LogErrorAndDefault,
};

/// The system document picker, behind the shared service trait.
pub(crate) struct AndroidFileDialogs {
    app: AndroidApp,
    java: Arc<Java>,
}

impl AndroidFileDialogs {
    /// Installs the picker as the process's file chooser when `app`'s activity is a `TelarActivity`, registering the method its answers come back through; otherwise warns and installs nothing.
    pub(crate) fn install(app: &AndroidApp) {
        match with_activity(app, Java::find) {
            Ok(Some(java)) => services_core::set_file_dialogs(Arc::new(Self {
                app: app.clone(),
                java: Arc::new(java),
            })),
            Ok(None) => tracing::warn!(
                "the activity is not a {ACTIVITY_CLASS}, so no file dialog can open; declare it as the app's activity"
            ),
            Err(error) => {
                tracing::warn!(%error, "the activity is unreachable over JNI, so no file dialog can open");
            }
        }
    }

    /// Keeps `asked` waiting under a fresh request code and opens the picker with `show`; answers `asked` as a cancel when the picker could not open.
    fn ask(&self, asked: Asked, show: impl FnOnce(&mut Env, &JObject, jint) -> Result<()>) {
        let code = waiting().insert(asked);
        if let Err(error) = with_activity(&self.app, |env, activity| show(env, activity, code)) {
            tracing::warn!(%error, "the document picker did not open");
            let asked = waiting().take(code);
            if let Some(asked) = asked {
                asked.answer(Vec::new());
            }
        }
    }
}

impl FileDialogs for AndroidFileDialogs {
    fn open(&self, request: FileDialog, multiple: bool, reply: Reply<Vec<PickedFile>>) {
        let mime_types = self.java.mime_types(&request);
        let asked = Asked::Open {
            java: self.java.clone(),
            reply,
        };
        self.ask(asked, |env, activity, code| {
            let types = JObjectArray::<JString>::new(env, mime_types.len(), JString::null())?;
            for (index, mime_type) in mime_types.iter().enumerate() {
                let mime_type = env.new_string(mime_type)?;
                types.set_element(env, index, &mime_type)?;
            }
            env.call_method(
                activity,
                jni_str!("pick"),
                jni_sig!("(I[Ljava/lang/String;Z)V"),
                &[
                    JValue::Int(code),
                    JValue::Object(&types),
                    JValue::Bool(multiple),
                ],
            )?;
            Ok(())
        });
    }

    fn save(&self, request: FileDialog, contents: Vec<u8>, reply: Reply<bool>) {
        let mime_type = save_extension(&request)
            .and_then(|extension| self.java.mime_type(extension))
            .unwrap_or_else(|| UNKNOWN_MIME_TYPE.to_owned());
        let name = request.file_name;
        let asked = Asked::Save {
            java: self.java.clone(),
            contents,
            reply,
        };
        self.ask(asked, |env, activity, code| {
            let name = match &name {
                Some(name) => JObject::from(env.new_string(name)?),
                None => JObject::null(),
            };
            let mime_type = env.new_string(&mime_type)?;
            env.call_method(
                activity,
                jni_str!("create"),
                jni_sig!("(ILjava/lang/String;Ljava/lang/String;)V"),
                &[
                    JValue::Int(code),
                    JValue::Object(&name),
                    JValue::Object(&mime_type),
                ],
            )?;
            Ok(())
        });
    }
}

/// A request waiting on the picker, and where its answer goes.
enum Asked {
    Open {
        java: Arc<Java>,
        reply: Reply<Vec<PickedFile>>,
    },
    Save {
        java: Arc<Java>,
        contents: Vec<u8>,
        reply: Reply<bool>,
    },
}

impl Asked {
    /// Replies with what the picker answered, `uris` being empty for a cancel: the picked documents, or whether the contents were written to the one created.
    fn answer(self, uris: Vec<String>) {
        match self {
            Self::Open { java, reply } => {
                reply(uris.into_iter().map(|uri| java.picked(uri)).collect());
            }
            Self::Save {
                java,
                contents,
                reply,
            } => reply(uris.first().is_some_and(|uri| java.write(uri, &contents))),
        }
    }
}

/// Where the picker answers the request under `code` with the documents' URIs. Runs on Android's UI thread, so the answer is worked out on a thread of its own: it queries providers and may write a whole file.
fn answered<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    code: jint,
    uris: JObjectArray<'local, JString<'local>>,
) -> Result<()> {
    let asked = waiting().take(code);
    let Some(asked) = asked else {
        tracing::debug!(
            code,
            "the document picker answered a request nothing waits on"
        );
        return Ok(());
    };
    let uris = strings(env, &uris).unwrap_or_else(|error| {
        tracing::warn!(%error, "the document picker's answer is unreadable");
        Vec::new()
    });
    let spawned = std::thread::Builder::new()
        .name("telar-document".into())
        .spawn(move || asked.answer(uris));
    if let Err(error) = spawned {
        tracing::error!(%error, "no thread could take the document picker's answer");
    }
    Ok(())
}

fn strings(env: &mut Env, array: &JObjectArray<JString>) -> Result<Vec<String>> {
    (0..array.len(env)?)
        .map(|index| array.get_element(env, index)?.try_to_string(env))
        .collect()
}

/// The activity's class or the ancestor of it that is `TelarActivity`; `None` when no class in its line is.
fn activity_class<'local>(
    env: &mut Env<'local>,
    activity: &JObject,
) -> Result<Option<JClass<'local>>> {
    let mut class = Some(env.get_object_class(activity)?);
    while let Some(current) = class {
        if current.get_name(env)?.try_to_string(env)? == ACTIVITY_CLASS {
            return Ok(Some(current));
        }
        class = env.get_superclass(&current)?;
    }
    Ok(None)
}

/// What the picker's documents are reached through from any thread.
struct Java {
    vm: JavaVM,
    // The app's class loader alone finds `TelarActivity`, so a worker thread, which looks classes up through the system one, calls its helpers through this reference.
    class: Global<JClass<'static>>,
    // The application's rather than the activity's, so a document stays readable after the activity that picked it is recreated.
    context: Global<JObject<'static>>,
}

impl Java {
    /// Registers [`answered`] on `activity`'s `TelarActivity` class and keeps what its helpers need; `None` when the activity is not one.
    fn find(env: &mut Env, activity: &JObject) -> Result<Option<Self>> {
        let Some(class) = activity_class(env, activity)? else {
            return Ok(None);
        };
        // SAFETY: `native_method!` checked `answered` against the signature it registers.
        unsafe { env.register_native_methods(&class, &[ANSWERED]) }?;
        let context = env
            .call_method(
                activity,
                jni_str!("getApplicationContext"),
                jni_sig!("()Landroid/content/Context;"),
                &[],
            )?
            .l()?;
        Ok(Some(Self {
            vm: env.get_java_vm()?,
            class: env.new_global_ref(&class)?,
            context: env.new_global_ref(&context)?,
        }))
    }

    /// The MIME types of the extensions `request`'s filters accept, each once, skipping those the system knows none for.
    fn mime_types(&self, request: &FileDialog) -> Vec<String> {
        let mut types = Vec::new();
        for mime_type in filter_extensions(request)
            .into_iter()
            .filter_map(|extension| self.mime_type(extension))
        {
            if !types.contains(&mime_type) {
                types.push(mime_type);
            }
        }
        types
    }

    /// The MIME type the system knows files with `extension` by.
    fn mime_type(&self, extension: &str) -> Option<String> {
        self.vm
            .attach_current_thread(|env| {
                let extension = env.new_string(extension)?;
                let mime_type = env
                    .call_static_method(
                        &*self.class,
                        jni_str!("mimeType"),
                        jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
                        &[JValue::Object(&extension)],
                    )?
                    .l()?;
                string_of(env, mime_type)
            })
            .inspect_err(
                |error| tracing::warn!(%error, extension, "no MIME type for the extension"),
            )
            .ok()
            .flatten()
    }

    /// The document at `uri` as a picked file, named and sized as its provider reports.
    fn picked(self: &Arc<Self>, uri: String) -> PickedFile {
        let name = self
            .with_document(&uri, |env, class, context, document| {
                let name = env
                    .call_static_method(
                        class,
                        jni_str!("displayName"),
                        jni_sig!("(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;"),
                        &[JValue::Object(context), JValue::Object(document)],
                    )?
                    .l()?;
                string_of(env, name)
            })
            .inspect_err(|error| tracing::warn!(%error, uri, "the document's name is unreadable"))
            .ok()
            .flatten();
        let size = self
            .with_document(&uri, |env, class, context, document| {
                env.call_static_method(
                    class,
                    jni_str!("size"),
                    jni_sig!("(Landroid/content/Context;Ljava/lang/String;)J"),
                    &[JValue::Object(context), JValue::Object(document)],
                )?
                .j()
            })
            .inspect_err(|error| tracing::warn!(%error, uri, "the document's size is unreadable"))
            .ok()
            .and_then(|size| u64::try_from(size).ok());
        let source = Arc::new(Document {
            java: self.clone(),
            uri,
        });
        PickedFile::new(name.unwrap_or_default(), size, source)
    }

    /// The whole contents of the document at `uri`, read on the calling thread.
    fn read(&self, uri: &str) -> io::Result<Vec<u8>> {
        self.with_document(uri, |env, class, context, document| {
            let bytes = env
                .call_static_method(
                    class,
                    jni_str!("read"),
                    jni_sig!("(Landroid/content/Context;Ljava/lang/String;)[B"),
                    &[JValue::Object(context), JValue::Object(document)],
                )?
                .l()?;
            let bytes = env.cast_local::<JByteArray>(bytes)?;
            env.convert_byte_array(&bytes)
        })
        .map_err(io_error)
    }

    /// Writes `contents` as the whole of the document at `uri`; whether they were written.
    fn write(&self, uri: &str, contents: &[u8]) -> bool {
        self.with_document(uri, |env, class, context, document| {
            let contents = env.byte_array_from_slice(contents)?;
            env.call_static_method(
                class,
                jni_str!("write"),
                jni_sig!("(Landroid/content/Context;Ljava/lang/String;[B)Z"),
                &[
                    JValue::Object(context),
                    JValue::Object(document),
                    JValue::Object(&contents),
                ],
            )?
            .z()
        })
        .inspect_err(|error| tracing::warn!(%error, uri, "the document is unwritable"))
        .unwrap_or(false)
    }

    /// Runs `f` on the calling thread, attached to the VM, with the activity class, the application context and `uri` as a Java string.
    fn with_document<T>(
        &self,
        uri: &str,
        f: impl FnOnce(&mut Env, &JClass<'static>, &JObject<'static>, &JString) -> Result<T>,
    ) -> Result<T> {
        self.vm.attach_current_thread(|env| {
            let document = env.new_string(uri)?;
            f(env, &self.class, self.context.as_obj(), &document)
        })
    }
}

fn io_error(error: Error) -> io::Error {
    match error {
        Error::CaughtJavaException { name, msg, .. } => {
            io::Error::new(error_kind(&name), format!("{name}: {msg}"))
        }
        other => io::Error::other(other.to_string()),
    }
}

/// A picked document, read through its content URI.
struct Document {
    java: Arc<Java>,
    uri: String,
}

impl PickedSource for Document {
    fn read(&self, reply: Reply<io::Result<Vec<u8>>>) {
        reply(self.java.read(&self.uri));
    }
}
