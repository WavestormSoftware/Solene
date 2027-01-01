//! The freedesktop Secret Service.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use secret_service::blocking::{Collection, Item, SecretService};
use secret_service::{EncryptionType, Error};

use super::{Answer, Attributes, Entry, Keyring, KeyringError, Secret};

/// The keyring of the desktop. One call at a time, so that the user never gets
/// two questions to unlock it.
#[derive(Default)]
pub(super) struct Desktop {
    turn: Mutex<()>,
}

/// The text of the original error stays out: it can hold names of entries.
fn plain(error: Error) -> KeyringError {
    match error {
        Error::Unavailable => KeyringError::NoService,
        Error::Locked => KeyringError::Locked,
        Error::Prompt | Error::PromptDisconnected => KeyringError::Denied,
        _ => KeyringError::Failed,
    }
}

fn borrowed(attributes: &Attributes) -> HashMap<&str, &str> {
    attributes
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

impl Desktop {
    fn run<T>(&self, work: impl FnOnce(&SecretService<'_>) -> Result<T, Error>) -> Answer<T> {
        let _turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let service = match SecretService::connect(EncryptionType::Dh) {
            Ok(service) => service,
            // No session bus, or nobody on it that answers to the name.
            Err(Error::Zbus(_) | Error::ZbusFdo(_)) => return Err(KeyringError::NoService),
            Err(error) => return Err(plain(error)),
        };
        work(&service).map_err(plain)
    }
}

fn target<'a>(service: &'a SecretService<'a>) -> Result<Collection<'a>, Error> {
    let collection = match service.get_any_collection() {
        Err(Error::NoResult) => service.create_collection("Default", "default")?,
        other => other?,
    };
    if collection.is_locked()? {
        collection.unlock()?;
    }
    Ok(collection)
}

fn find<'a>(
    service: &'a SecretService<'a>,
    attributes: &Attributes,
) -> Result<Vec<Item<'a>>, Error> {
    let found = service.search_items(borrowed(attributes))?;
    Ok(found.unlocked.into_iter().chain(found.locked).collect())
}

fn unlock(item: &Item<'_>) -> Result<(), Error> {
    if item.is_locked()? {
        item.unlock()?;
    }
    Ok(())
}

impl Keyring for Desktop {
    fn get(&self, attributes: &Attributes) -> Answer<Option<Secret>> {
        self.run(|service| {
            let items = find(service, attributes)?;
            let Some(item) = items.first() else {
                return Ok(None);
            };
            unlock(item)?;
            Ok(String::from_utf8(item.get_secret()?).ok().map(Secret))
        })
    }

    fn set(&self, label: &str, attributes: &Attributes, secret: &Secret) -> Answer<()> {
        self.run(|service| {
            let bytes = secret.expose().as_bytes();
            target(service)?
                .create_item(label, borrowed(attributes), bytes, true, "text/plain")
                .map(|_| ())
        })
    }

    fn delete(&self, attributes: &Attributes) -> Answer<usize> {
        self.run(|service| {
            let items = find(service, attributes)?;
            for item in &items {
                unlock(item)?;
                item.delete()?;
            }
            Ok(items.len())
        })
    }

    fn list(&self, attributes: &Attributes) -> Answer<Vec<Entry>> {
        self.run(|service| {
            find(service, attributes)?
                .iter()
                .map(|item| {
                    Ok(Entry {
                        label: item.get_label()?,
                        attributes: item.get_attributes()?.into_iter().collect(),
                    })
                })
                .collect()
        })
    }
}
