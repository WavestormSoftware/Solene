//! Passwords in the desktop's keyring, through the freedesktop Secret Service.
//!
//! Calls can wait for the user to unlock the keyring, so they never run on the
//! UI thread: [`State::with_keyring`] runs one on a worker and brings the
//! answer back. Nothing here writes a password to a log, a file or an error.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use crate::state::State;

/// Names an entry. Attributes are stored unencrypted: no secrets in them.
pub(crate) type Attributes = BTreeMap<String, String>;

/// Attributes from pairs. Every entry of Solene carries `application`.
pub(crate) fn attributes(pairs: &[(&str, &str)]) -> Attributes {
    std::iter::once(&("application", "solene"))
        .chain(pairs)
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

/// A password. It can't be printed by accident.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Secret(String);

impl Secret {
    pub(crate) fn new(text: String) -> Self {
        Self(text)
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyringError {
    /// No keyring program runs on this desktop.
    NoService,
    Locked,
    /// The user closed the question of the keyring.
    Denied,
    Failed,
}

impl std::fmt::Display for KeyringError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoService => "This desktop has no keyring.",
            Self::Locked => "Your keyring is locked.",
            Self::Denied => "You didn't unlock your keyring.",
            Self::Failed => "Your keyring gave an error.",
        })
    }
}

pub(crate) type Answer<T> = Result<T, KeyringError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) label: String,
    pub(crate) attributes: Attributes,
}

/// Where passwords live. An entry matches when it has all given attributes.
/// The functions block; see [`State::with_keyring`].
pub(crate) trait Keyring: Send + Sync {
    fn get(&self, attributes: &Attributes) -> Answer<Option<Secret>>;
    /// Replaces the entry with the same attributes.
    fn set(&self, label: &str, attributes: &Attributes, secret: &Secret) -> Answer<()>;
    /// Deletes every match and says how many there were.
    #[allow(unused)]
    fn delete(&self, attributes: &Attributes) -> Answer<usize>;
    /// Every match without its password.
    #[allow(unused)]
    fn list(&self, attributes: &Attributes) -> Answer<Vec<Entry>>;
}

impl State {
    /// Run `work` with the keyring on a worker, then `then` with its answer.
    pub(crate) fn with_keyring<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&dyn Keyring) -> Answer<T> + Send + 'static,
        then: impl FnOnce(&mut State, Answer<T>) + 'static,
    ) {
        let keyring = crate::parts::privacy::keyring(self);
        self.background(move || work(&*keyring), then);
    }
}

/// Keeps passwords until the program ends. For tests and snapshots.
#[derive(Default)]
pub(crate) struct Memory {
    entries: Mutex<Vec<(Entry, Secret)>>,
    /// Makes every call fail.
    #[cfg(test)]
    pub(crate) broken: Mutex<Option<KeyringError>>,
}

impl Memory {
    fn entries(&self) -> Answer<std::sync::MutexGuard<'_, Vec<(Entry, Secret)>>> {
        #[cfg(test)]
        if let Some(error) = *self.broken.lock().unwrap() {
            return Err(error);
        }
        Ok(self.entries.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn matches(entry: &Entry, wanted: &Attributes) -> bool {
    wanted
        .iter()
        .all(|(name, value)| entry.attributes.get(name) == Some(value))
}

impl Keyring for Memory {
    fn get(&self, attributes: &Attributes) -> Answer<Option<Secret>> {
        let entries = self.entries()?;
        let found = entries.iter().find(|(entry, _)| matches(entry, attributes));
        Ok(found.map(|(_, secret)| secret.clone()))
    }

    fn set(&self, label: &str, attributes: &Attributes, secret: &Secret) -> Answer<()> {
        let mut entries = self.entries()?;
        entries.retain(|(entry, _)| entry.attributes != *attributes);
        let entry = Entry {
            label: label.to_string(),
            attributes: attributes.clone(),
        };
        entries.push((entry, secret.clone()));
        Ok(())
    }

    fn delete(&self, attributes: &Attributes) -> Answer<usize> {
        let mut entries = self.entries()?;
        let before = entries.len();
        entries.retain(|(entry, _)| !matches(entry, attributes));
        Ok(before - entries.len())
    }

    fn list(&self, attributes: &Attributes) -> Answer<Vec<Entry>> {
        let entries = self.entries()?;
        let found = entries
            .iter()
            .filter(|(entry, _)| matches(entry, attributes));
        Ok(found.map(|(entry, _)| entry.clone()).collect())
    }
}

/// The keyring of the desktop. One call at a time, so that the user never gets
/// two questions to unlock it.
#[derive(Default)]
struct Desktop {
    turn: Mutex<()>,
}

pub(crate) fn desktop() -> Arc<dyn Keyring> {
    Arc::new(Desktop::default())
}

use secret_service::blocking::{Collection, Item, SecretService};
use secret_service::{EncryptionType, Error};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_match_by_attributes_and_hide_their_password() {
        let keyring = Memory::default();
        let a = attributes(&[("site", "a"), ("user", "x")]);
        let b = attributes(&[("site", "b")]);
        keyring.set("A", &a, &Secret::new("one".into())).unwrap();
        keyring.set("A", &a, &Secret::new("two".into())).unwrap();
        keyring.set("B", &b, &Secret::new("three".into())).unwrap();
        let site = attributes(&[("site", "a")]);
        let found = keyring.get(&site).unwrap().unwrap();
        assert_eq!(found.expose(), "two");
        assert_eq!(format!("{found:?}"), "Secret(..)");
        assert_eq!(keyring.list(&attributes(&[])).unwrap().len(), 2);
        assert_eq!(keyring.delete(&site), Ok(1));
        assert_eq!(keyring.get(&a), Ok(None));
    }
}
