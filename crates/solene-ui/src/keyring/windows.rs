//! Windows has no keyring with attributes. Its data protection encrypts with a
//! key of the Windows account, so Solene keeps one encrypted file.

use std::path::PathBuf;

use solene_windows::{seal, unseal};

use super::{Answer, Attributes, Entry, Keyring, KeyringError, Memory, Secret};

pub(super) struct AccountFile {
    path: PathBuf,
}

impl AccountFile {
    pub(super) fn new() -> Self {
        Self {
            path: solene_core::default_data_dir().join("passwords.dat"),
        }
    }

    /// Runs `work` on the decrypted entries while no other window does.
    fn run<T>(&self, keep: bool, work: impl FnOnce(&Memory) -> Answer<T>) -> Answer<T> {
        let failed = |_| KeyringError::Failed;
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        let lock = std::fs::File::create(self.path.with_extension("lock")).map_err(failed)?;
        lock.lock().map_err(failed)?;

        let saved: Vec<(String, Attributes, String)> = match std::fs::read(&self.path) {
            Ok(bytes) => {
                let text = unseal(&bytes).ok_or(KeyringError::Failed)?;
                serde_json::from_slice(&text).map_err(|_| KeyringError::Failed)?
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(_) => return Err(KeyringError::Failed),
        };
        let memory = Memory::default();
        for (label, attributes, secret) in saved {
            memory.set(&label, &attributes, &Secret::new(secret))?;
        }
        let answer = work(&memory)?;
        if keep {
            let entries = memory.entries()?;
            let all: Vec<_> = entries
                .iter()
                .map(|(entry, secret)| (&entry.label, &entry.attributes, secret.expose()))
                .collect();
            let text = serde_json::to_vec(&all).map_err(|_| KeyringError::Failed)?;
            let bytes = seal(&text).ok_or(KeyringError::Failed)?;
            solene_core::write_atomic(&self.path, &bytes).map_err(|_| KeyringError::Failed)?;
        }
        Ok(answer)
    }
}

impl Keyring for AccountFile {
    fn get(&self, attributes: &Attributes) -> Answer<Option<Secret>> {
        self.run(false, |memory| memory.get(attributes))
    }

    fn set(&self, label: &str, attributes: &Attributes, secret: &Secret) -> Answer<()> {
        self.run(true, |memory| memory.set(label, attributes, secret))
    }

    fn delete(&self, attributes: &Attributes) -> Answer<usize> {
        self.run(true, |memory| memory.delete(attributes))
    }

    fn list(&self, attributes: &Attributes) -> Answer<Vec<Entry>> {
        self.run(false, |memory| memory.list(attributes))
    }
}
