//! A key the Android keystore makes and never hands over, and the secrets it seals, each in a file of the application's own that is not backed up: the key does not leave the device, so a copy of the file could not be opened on another.

use std::io::ErrorKind;
use std::panic::catch_unwind;
use std::path::PathBuf;

use jni::errors::Error;
use jni::objects::{JByteArray, JObject, JObjectArray, JString, JValue};
use jni::{Env, JavaVM, jni_sig, jni_str};

use crate::{SecretBytes, SecretError, SecretStore};

const PROVIDER: &str = "AndroidKeyStore";
const ALIAS: &str = "telar-secrets";
const CIPHER: &str = "AES/GCM/NoPadding";
const KEY_BITS: i32 = 256;
const TAG_BITS: i32 = 128;
const NONCE_SIZE: usize = 12;
const ENCRYPT: i32 = 1;
const DECRYPT: i32 = 2;

/// The keystore is the application's own, so its id names nothing here.
pub(crate) struct Keystore;

/// What a sealed secret fails to open with where its key is gone or is not the one that sealed it.
const UNOPENABLE: [&str; 4] = [
    "java.security.UnrecoverableKeyException",
    "javax.crypto.AEADBadTagException",
    "javax.crypto.BadPaddingException",
    "android.security.keystore.KeyPermanentlyInvalidatedException",
];

fn told(error: &Error) -> SecretError {
    match error {
        Error::CaughtJavaException { name, .. } if UNOPENABLE.contains(&name.as_str()) => {
            SecretError::Unreadable { version: None }
        }
        Error::CaughtJavaException { name, msg, .. } => {
            SecretError::Failed(format!("{name}: {msg}"))
        }
        error => SecretError::Failed(error.to_string()),
    }
}

/// Runs `run` with the Java side of the activity the application runs in.
fn with_context<R>(
    run: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<R, Error>,
) -> Result<R, SecretError> {
    let context = catch_unwind(ndk_context::android_context).map_err(|_| {
        SecretError::NoStore("the keystore is an activity's, and this runs in none".to_owned())
    })?;
    // SAFETY: the activity the application runs in set both pointers, and they hold for as long as it does.
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: as above; it is the activity's own reference, which this one borrows.
        let activity = unsafe { JObject::from_raw(env, context.context().cast()) };
        run(env, &activity)
    })
    .map_err(|error| told(&error))
}

fn file_of(key: &str) -> Result<PathBuf, SecretError> {
    let dir = with_context(|env, activity| {
        let dir = env
            .call_method(
                activity,
                jni_str!("getNoBackupFilesDir"),
                jni_sig!("()Ljava/io/File;"),
                &[],
            )?
            .l()?;
        let path = env
            .call_method(
                &dir,
                jni_str!("getAbsolutePath"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        Ok(env.cast_local::<JString>(path)?.to_string())
    })?;
    Ok(PathBuf::from(dir).join("secrets").join(key))
}

/// The key every secret of the application is sealed with, or `None` where the keystore has none.
fn sealing_key<'local>(env: &mut Env<'local>) -> Result<Option<JObject<'local>>, Error> {
    let provider = env.new_string(PROVIDER)?;
    let store = env
        .call_static_method(
            jni_str!("java/security/KeyStore"),
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;)Ljava/security/KeyStore;"),
            &[JValue::Object(&provider)],
        )?
        .l()?;
    env.call_method(
        &store,
        jni_str!("load"),
        jni_sig!("(Ljava/security/KeyStore$LoadStoreParameter;)V"),
        &[JValue::Object(&JObject::null())],
    )?;
    let alias = env.new_string(ALIAS)?;
    let key = env
        .call_method(
            &store,
            jni_str!("getKey"),
            jni_sig!("(Ljava/lang/String;[C)Ljava/security/Key;"),
            &[JValue::Object(&alias), JValue::Object(&JObject::null())],
        )?
        .l()?;
    Ok((!key.is_null()).then_some(key))
}

fn names<'local>(env: &mut Env<'local>, name: &str) -> Result<JObjectArray<'local>, Error> {
    let name = env.new_string(name)?;
    env.new_object_array(1, jni_str!("java/lang/String"), &name)
}

fn make_sealing_key<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, Error> {
    const PURPOSES: i32 = ENCRYPT | DECRYPT;
    let alias = env.new_string(ALIAS)?;
    let builder = env.new_object(
        jni_str!("android/security/keystore/KeyGenParameterSpec$Builder"),
        jni_sig!("(Ljava/lang/String;I)V"),
        &[JValue::Object(&alias), JValue::Int(PURPOSES)],
    )?;
    let modes = names(env, "GCM")?;
    env.call_method(
        &builder,
        jni_str!("setBlockModes"),
        jni_sig!("([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Object(&modes)],
    )?;
    let paddings = names(env, "NoPadding")?;
    env.call_method(
        &builder,
        jni_str!("setEncryptionPaddings"),
        jni_sig!("([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Object(&paddings)],
    )?;
    env.call_method(
        &builder,
        jni_str!("setKeySize"),
        jni_sig!("(I)Landroid/security/keystore/KeyGenParameterSpec$Builder;"),
        &[JValue::Int(KEY_BITS)],
    )?;
    let asked = env
        .call_method(
            &builder,
            jni_str!("build"),
            jni_sig!("()Landroid/security/keystore/KeyGenParameterSpec;"),
            &[],
        )?
        .l()?;
    let algorithm = env.new_string("AES")?;
    let provider = env.new_string(PROVIDER)?;
    let maker = env
        .call_static_method(
            jni_str!("javax/crypto/KeyGenerator"),
            jni_str!("getInstance"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;"),
            &[JValue::Object(&algorithm), JValue::Object(&provider)],
        )?
        .l()?;
    env.call_method(
        &maker,
        jni_str!("init"),
        jni_sig!("(Ljava/security/spec/AlgorithmParameterSpec;)V"),
        &[JValue::Object(&asked)],
    )?;
    env.call_method(
        &maker,
        jni_str!("generateKey"),
        jni_sig!("()Ljavax/crypto/SecretKey;"),
        &[],
    )?
    .l()
}

fn cipher<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, Error> {
    let transformation = env.new_string(CIPHER)?;
    env.call_static_method(
        jni_str!("javax/crypto/Cipher"),
        jni_str!("getInstance"),
        jni_sig!("(Ljava/lang/String;)Ljavax/crypto/Cipher;"),
        &[JValue::Object(&transformation)],
    )?
    .l()
}

/// Has `cipher` work through `bytes`, bound to the name they are kept under so that one file put in place of another does not open.
fn finish(
    env: &mut Env<'_>,
    cipher: &JObject<'_>,
    name: &str,
    bytes: &[u8],
) -> Result<Vec<u8>, Error> {
    let name = env.byte_array_from_slice(name.as_bytes())?;
    env.call_method(
        cipher,
        jni_str!("updateAAD"),
        jni_sig!("([B)V"),
        &[JValue::Object(&name)],
    )?;
    let bytes = env.byte_array_from_slice(bytes)?;
    let done = env
        .call_method(
            cipher,
            jni_str!("doFinal"),
            jni_sig!("([B)[B"),
            &[JValue::Object(&bytes)],
        )?
        .l()?;
    let done = env.cast_local::<JByteArray>(done)?;
    env.convert_byte_array(&done)
}

fn sealing_key_or_new<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, Error> {
    match sealing_key(env)? {
        Some(key) => Ok(key),
        None => make_sealing_key(env),
    }
}

/// The nonce the keystore chose, then `secret` sealed with the key `key` answers.
fn sealed(
    name: &str,
    secret: &SecretBytes,
    key: for<'local> fn(&mut Env<'local>) -> Result<JObject<'local>, Error>,
) -> Result<Vec<u8>, SecretError> {
    with_context(|env, _| {
        let key = key(env)?;
        let cipher = cipher(env)?;
        env.call_method(
            &cipher,
            jni_str!("init"),
            jni_sig!("(ILjava/security/Key;)V"),
            &[JValue::Int(ENCRYPT), JValue::Object(&key)],
        )?;
        let nonce = env
            .call_method(&cipher, jni_str!("getIV"), jni_sig!("()[B"), &[])?
            .l()?;
        let nonce = env.cast_local::<JByteArray>(nonce)?;
        let mut sealed = env.convert_byte_array(&nonce)?;
        sealed.extend(finish(env, &cipher, name, secret)?);
        Ok(sealed)
    })
}

fn unsealed(name: &str, sealed: &[u8]) -> Result<SecretBytes, SecretError> {
    let unreadable = || SecretError::Unreadable { version: None };
    let (nonce, sealed) = sealed.split_at_checked(NONCE_SIZE).ok_or_else(unreadable)?;
    let secret = with_context(|env, _| {
        let Some(key) = sealing_key(env)? else {
            return Ok(None);
        };
        let nonce = env.byte_array_from_slice(nonce)?;
        let parameters = env.new_object(
            jni_str!("javax/crypto/spec/GCMParameterSpec"),
            jni_sig!("(I[B)V"),
            &[JValue::Int(TAG_BITS), JValue::Object(&nonce)],
        )?;
        let cipher = cipher(env)?;
        env.call_method(
            &cipher,
            jni_str!("init"),
            jni_sig!("(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V"),
            &[
                JValue::Int(DECRYPT),
                JValue::Object(&key),
                JValue::Object(&parameters),
            ],
        )?;
        finish(env, &cipher, name, sealed).map(Some)
    })?;
    secret.map(SecretBytes::from).ok_or_else(unreadable)
}

fn failed(error: &std::io::Error) -> SecretError {
    SecretError::Failed(error.to_string())
}

impl SecretStore for Keystore {
    fn name(&self) -> String {
        "the keystore".to_owned()
    }

    fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
        let sealed = std::fs::read(file_of(key)?).map_err(|error| match error.kind() {
            ErrorKind::NotFound => SecretError::NothingKept,
            _ => failed(&error),
        })?;
        unsealed(key, &sealed)
    }

    fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError> {
        let sealed = match sealed(key, secret, sealing_key_or_new) {
            Err(SecretError::Unreadable { .. }) => sealed(key, secret, make_sealing_key),
            sealed => sealed,
        }?;
        telar::write_atomically(&file_of(key)?, &sealed).map_err(|error| failed(&error))
    }

    fn forget(&self, key: &str) -> Result<(), SecretError> {
        match std::fs::remove_file(file_of(key)?) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(&error)),
            _ => Ok(()),
        }
    }
}
