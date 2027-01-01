//! Against a Secret Service made here, over a socket pair of its own: no bus is connected to, so the keyring of whoever runs them is out of reach.

use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};

use zbus::object_server::SignalEmitter;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Guid, ObjectServer, interface};

use super::*;

const SERVICE: &str = "/org/freedesktop/secrets";
const COLLECTION: &str = "/org/freedesktop/secrets/collection/login";
const PROMPT: &str = "/org/freedesktop/secrets/prompt/p1";
const NOWHERE: &str = "/";

type Attributes = HashMap<String, String>;
/// The session, the parameters, the secret and its content type.
type Sealed = (OwnedObjectPath, Vec<u8>, Vec<u8>, String);

#[derive(Clone)]
struct Entry {
    number: u32,
    attributes: Attributes,
    secret: Vec<u8>,
}

/// What a keyring holds, and what the person in front of it answers when it asks.
struct Keyring {
    entries: Vec<Entry>,
    made: u32,
    has_collection: bool,
    is_locked: bool,
    says_yes: bool,
    asked: u32,
}

#[derive(Clone)]
struct Shared(Arc<Mutex<Keyring>>);

impl Shared {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Keyring {
            entries: Vec::new(),
            made: 0,
            has_collection: true,
            is_locked: false,
            says_yes: true,
            asked: 0,
        })))
    }

    fn open(&self) -> MutexGuard<'_, Keyring> {
        self.0.lock().unwrap()
    }

    /// A store that reaches this keyring over a new socket pair each time.
    fn store(&self, application: &str) -> SecretServiceStore {
        let keyring = self.clone();
        let servers = Mutex::new(Vec::new());
        let id = AppId::parse(application).unwrap();
        SecretServiceStore::reached_by(&id, move || {
            let (client, server) = UnixStream::pair()?;
            let keyring = keyring.clone();
            let serving = std::thread::spawn(move || keyring.serve(server));
            let connection = zbus::blocking::connection::Builder::async_io_unix_stream(client)
                .p2p()
                .build()?;
            servers.lock().unwrap().push(serving.join().unwrap()?);
            Ok(connection)
        })
    }

    fn serve(self, socket: UnixStream) -> zbus::Result<Connection> {
        let numbers: Vec<u32> = self
            .open()
            .entries
            .iter()
            .map(|entry| entry.number)
            .collect();
        let mut builder = zbus::blocking::connection::Builder::async_io_unix_stream(socket)
            .server(Guid::generate())?
            .p2p()
            .serve_at(SERVICE, Service(self.clone()))?
            .serve_at(COLLECTION, InCollection(self.clone()))?
            .serve_at(PROMPT, Prompt(self.clone()))?;
        for number in numbers {
            builder = builder.serve_at(path_of(number), InEntry(self.clone(), number))?;
        }
        builder.build()
    }
}

fn path_of(number: u32) -> OwnedObjectPath {
    path(&format!("{COLLECTION}/{number}"))
}

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text.to_owned()).unwrap()
}

struct Service(Shared);

#[interface(name = "org.freedesktop.Secret.Service")]
impl Service {
    fn open_session(
        &self,
        algorithm: &str,
        _input: OwnedValue,
    ) -> fdo::Result<(OwnedValue, OwnedObjectPath)> {
        match algorithm {
            "plain" => Ok((
                Value::from("").try_to_owned().unwrap(),
                path("/org/freedesktop/secrets/session/s1"),
            )),
            other => Err(fdo::Error::NotSupported(other.to_owned())),
        }
    }

    fn read_alias(&self, name: &str) -> OwnedObjectPath {
        match name == DEFAULT_COLLECTION && self.0.open().has_collection {
            true => path(COLLECTION),
            false => path(NOWHERE),
        }
    }

    fn create_collection(
        &self,
        _properties: HashMap<String, OwnedValue>,
        _alias: &str,
    ) -> (OwnedObjectPath, OwnedObjectPath) {
        (path(NOWHERE), path(PROMPT))
    }

    fn search_items(&self, attributes: Attributes) -> (Vec<OwnedObjectPath>, Vec<OwnedObjectPath>) {
        let keyring = self.0.open();
        let is_match = |entry: &&Entry| {
            attributes
                .iter()
                .all(|(name, value)| entry.attributes.get(name) == Some(value))
        };
        let found = keyring.entries.iter().filter(is_match);
        let found = found.map(|entry| path_of(entry.number)).collect();
        match keyring.is_locked {
            true => (Vec::new(), found),
            false => (found, Vec::new()),
        }
    }

    fn unlock(&self, objects: Vec<OwnedObjectPath>) -> (Vec<OwnedObjectPath>, OwnedObjectPath) {
        match self.0.open().is_locked {
            true => (Vec::new(), path(PROMPT)),
            false => (objects, path(NOWHERE)),
        }
    }
}

struct Prompt(Shared);

#[interface(name = "org.freedesktop.Secret.Prompt")]
impl Prompt {
    async fn prompt(
        &self,
        _window: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let says_yes = {
            let mut keyring = self.0.open();
            keyring.asked += 1;
            if keyring.says_yes {
                keyring.is_locked = false;
                keyring.has_collection = true;
            }
            keyring.says_yes
        };
        let result = Value::from(path(COLLECTION));
        Self::completed(&emitter, !says_yes, result).await?;
        Ok(())
    }

    #[zbus(signal)]
    async fn completed(
        emitter: &SignalEmitter<'_>,
        dismissed: bool,
        result: Value<'_>,
    ) -> zbus::Result<()>;
}

struct InCollection(Shared);

#[interface(name = "org.freedesktop.Secret.Collection")]
impl InCollection {
    #[zbus(property)]
    fn locked(&self) -> bool {
        self.0.open().is_locked
    }

    async fn create_item(
        &self,
        properties: HashMap<String, OwnedValue>,
        secret: Sealed,
        _replace: bool,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> fdo::Result<(OwnedObjectPath, OwnedObjectPath)> {
        let attributes = properties["org.freedesktop.Secret.Item.Attributes"]
            .try_clone()
            .unwrap();
        let number = {
            let mut keyring = self.0.open();
            keyring.made += 1;
            let number = keyring.made;
            keyring.entries.push(Entry {
                number,
                attributes: attributes.try_into().unwrap(),
                secret: secret.2,
            });
            number
        };
        server
            .at(path_of(number), InEntry(self.0.clone(), number))
            .await?;
        Ok((path_of(number), path(NOWHERE)))
    }
}

struct InEntry(Shared, u32);

#[interface(name = "org.freedesktop.Secret.Item")]
impl InEntry {
    #[zbus(property)]
    fn locked(&self) -> bool {
        self.0.open().is_locked
    }

    fn get_secret(&self, session: OwnedObjectPath) -> (Sealed,) {
        let keyring = self.0.open();
        let entry = keyring.entries.iter().find(|entry| entry.number == self.1);
        let secret = entry.unwrap().secret.clone();
        ((session, Vec::new(), secret, String::new()),)
    }

    fn set_secret(&self, secret: Sealed) {
        let mut keyring = self.0.open();
        let mut entries = keyring.entries.iter_mut();
        entries.find(|entry| entry.number == self.1).unwrap().secret = secret.2;
    }

    fn delete(&self) -> OwnedObjectPath {
        self.0.open().entries.retain(|entry| entry.number != self.1);
        path(NOWHERE)
    }
}

fn secret(text: &str) -> SecretBytes {
    SecretBytes::from(text.as_bytes().to_vec())
}

#[test]
fn a_secret_is_kept_read_replaced_and_forgotten() {
    let keyring = Shared::new();
    let store = keyring.store("com.example.Notes");
    assert_eq!(store.read("token"), Err(SecretError::NothingKept));
    store.keep("token", &secret("one")).unwrap();
    store.keep("token", &secret("two")).unwrap();
    assert_eq!(store.read("token"), Ok(secret("two")));
    assert_eq!(keyring.open().entries.len(), 1);
    store.forget("token").unwrap();
    assert_eq!(store.read("token"), Err(SecretError::NothingKept));
    store.forget("token").unwrap();
}

#[test]
fn two_applications_and_two_keys_do_not_meet() {
    let keyring = Shared::new();
    let notes = keyring.store("com.example.Notes");
    let mail = keyring.store("com.example.Mail");
    notes.keep("token", &secret("notes")).unwrap();
    mail.keep("token", &secret("mail")).unwrap();
    notes.keep("refresh", &secret("refresh")).unwrap();
    notes.forget("token").unwrap();
    assert_eq!(notes.read("token"), Err(SecretError::NothingKept));
    assert_eq!(notes.read("refresh"), Ok(secret("refresh")));
    assert_eq!(mail.read("token"), Ok(secret("mail")));
}

#[test]
fn a_locked_keyring_is_opened_by_asking_the_person() {
    let keyring = Shared::new();
    let store = keyring.store("com.example.Notes");
    store.keep("token", &secret("one")).unwrap();
    keyring.open().is_locked = true;
    assert_eq!(store.read("token"), Ok(secret("one")));
    assert_eq!(keyring.open().asked, 1);
}

#[test]
fn a_person_who_says_no_is_told_apart_from_nothing_kept() {
    let keyring = Shared::new();
    let store = keyring.store("com.example.Notes");
    store.keep("token", &secret("one")).unwrap();
    {
        let mut keyring = keyring.open();
        keyring.is_locked = true;
        keyring.says_yes = false;
    }
    assert_eq!(store.read("token"), Err(SecretError::Refused));
    let other = store.keep("other", &secret("two"));
    assert_eq!(other, Err(SecretError::Refused));
    assert_eq!(store.forget("token"), Err(SecretError::Refused));
    assert_eq!(keyring.open().entries.len(), 1);
}

#[test]
fn a_keyring_is_made_for_a_person_who_has_none() {
    let keyring = Shared::new();
    keyring.open().has_collection = false;
    let store = keyring.store("com.example.Notes");
    store.keep("token", &secret("one")).unwrap();
    assert_eq!(store.read("token"), Ok(secret("one")));
}

#[test]
fn no_bus_and_no_service_on_it_are_no_store() {
    let id = AppId::parse("com.example.Notes").unwrap();
    let no_bus = || Err(zbus::Error::Address("there is none".to_owned()));
    let store = SecretServiceStore::reached_by(&id, no_bus);
    assert!(matches!(store.read("token"), Err(SecretError::NoStore(_))));
    let absent = [
        fdo::Error::ServiceUnknown("absent".to_owned()),
        fdo::Error::NameHasNoOwner("absent".to_owned()),
    ];
    for error in absent {
        let said = told(Error::ZbusFdo(error));
        assert!(matches!(said, SecretError::NoStore(_)), "{said:?}");
    }
}
