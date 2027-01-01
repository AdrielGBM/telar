//! The Secret Service of the person's session, over D-Bus: whatever keyring or password manager answers there.

use std::collections::HashMap;

use secret_service::blocking::{Collection, Item, SecretService};
use secret_service::{EncryptionType, Error};
use telar::AppId;
use zbus::blocking::Connection;
use zbus::fdo;

use crate::{SecretBytes, SecretError, SecretStore};

const SCHEMA: &str = "org.freedesktop.Secret.Generic";
const DEFAULT_COLLECTION: &str = "default";
const IS_LOCKED: &str = "org.freedesktop.Secret.Error.IsLocked";

/// How the Secret Service is reached. A connection is made for each operation, so one started or replaced meanwhile is found.
type Connect = Box<dyn Fn() -> zbus::Result<Connection> + Send + Sync>;

pub(crate) struct SecretServiceStore {
    application: String,
    connect: Connect,
}

impl SecretServiceStore {
    pub(crate) fn of_session(id: &AppId) -> Self {
        Self::reached_by(id, Connection::session)
    }

    fn reached_by(
        id: &AppId,
        connect: impl Fn() -> zbus::Result<Connection> + Send + Sync + 'static,
    ) -> Self {
        Self {
            application: id.to_string(),
            connect: Box::new(connect),
        }
    }

    fn opened(&self) -> Result<SecretService<'static>, SecretError> {
        let connection = (self.connect)()
            .map_err(|error| SecretError::NoStore(format!("no session bus answers: {error}")))?;
        match SecretService::connect_with_existing(EncryptionType::Dh, connection.clone()) {
            Err(error) if is_not_supported(&error) => {
                SecretService::connect_with_existing(EncryptionType::Plain, connection)
            }
            opened => opened,
        }
        .map_err(told)
    }

    fn attributes<'a>(&'a self, key: &'a str) -> HashMap<&'a str, &'a str> {
        HashMap::from([
            ("xdg:schema", SCHEMA),
            ("application", self.application.as_str()),
            ("key", key),
        ])
    }

    /// Every entry under `key`, unlocked. More than one is what another program left.
    fn entries<'a>(
        &self,
        service: &'a SecretService<'a>,
        key: &str,
    ) -> Result<Vec<Item<'a>>, SecretError> {
        let found = service.search_items(self.attributes(key)).map_err(told)?;
        for locked in &found.locked {
            locked.unlock().map_err(told)?;
        }
        Ok(found.unlocked.into_iter().chain(found.locked).collect())
    }
}

/// The collection new entries go to, unlocked, made where the person has none yet.
fn default_collection<'a>(service: &'a SecretService<'a>) -> Result<Collection<'a>, SecretError> {
    let collection = match service.get_default_collection() {
        Err(Error::NoResult) => service.create_collection("Default keyring", DEFAULT_COLLECTION),
        found => found,
    }
    .map_err(told)?;
    if collection.is_locked().map_err(told)? {
        collection.unlock().map_err(told)?;
    }
    Ok(collection)
}

impl SecretStore for SecretServiceStore {
    fn name(&self) -> String {
        "the Secret Service".to_owned()
    }

    fn read(&self, key: &str) -> Result<SecretBytes, SecretError> {
        let service = self.opened()?;
        let found = service.search_items(self.attributes(key)).map_err(told)?;
        let entry = match (found.unlocked.first(), found.locked.first()) {
            (Some(unlocked), _) => unlocked,
            (None, Some(locked)) => {
                locked.unlock().map_err(told)?;
                locked
            }
            (None, None) => return Err(SecretError::NothingKept),
        };
        entry.get_secret().map(SecretBytes::from).map_err(told)
    }

    fn keep(&self, key: &str, secret: &SecretBytes) -> Result<(), SecretError> {
        const CONTENT_TYPE: &str = "application/json";
        let service = self.opened()?;
        let entries = self.entries(&service, key)?;
        if let Some((entry, others)) = entries.split_first() {
            entry.set_secret(secret, CONTENT_TYPE).map_err(told)?;
            return others
                .iter()
                .try_for_each(|other| other.delete().map_err(told));
        }
        let label = format!("{}: {key}", self.application);
        default_collection(&service)?
            .create_item(&label, self.attributes(key), secret, true, CONTENT_TYPE)
            .map(drop)
            .map_err(told)
    }

    fn forget(&self, key: &str) -> Result<(), SecretError> {
        let service = self.opened()?;
        self.entries(&service, key)?
            .iter()
            .try_for_each(|entry| entry.delete().map_err(told))
    }
}

/// The D-Bus error a call was answered with, if that is what went wrong.
fn answered_error(error: &Error) -> Option<fdo::Error> {
    match error {
        Error::Zbus(error) => Some(fdo::Error::from(error.clone())),
        Error::ZbusFdo(error) => Some(error.clone()),
        _ => None,
    }
}

fn is_not_supported(error: &Error) -> bool {
    matches!(answered_error(error), Some(fdo::Error::NotSupported(_)))
}

fn told(error: Error) -> SecretError {
    match &error {
        Error::Prompt | Error::Locked => return SecretError::Refused,
        Error::Zbus(zbus::Error::MethodError(name, ..)) if name.as_str() == IS_LOCKED => {
            return SecretError::Refused;
        }
        Error::Unavailable => return SecretError::NoStore(error.to_string()),
        _ => {}
    }
    match answered_error(&error) {
        Some(
            fdo::Error::ServiceUnknown(said)
            | fdo::Error::NameHasNoOwner(said)
            | fdo::Error::SpawnServiceNotFound(said),
        ) => SecretError::NoStore(format!("no Secret Service answers: {said}")),
        Some(fdo::Error::AccessDenied(_) | fdo::Error::AuthFailed(_)) => SecretError::Refused,
        _ => SecretError::Failed(error.to_string()),
    }
}

#[cfg(test)]
#[path = "linux.test.rs"]
mod tests;
