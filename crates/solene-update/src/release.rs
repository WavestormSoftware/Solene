use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use ed25519_dalek::pkcs8::DecodePublicKey;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const KEY: &str = include_str!("../../../dist/update-key.pem");

/// `1.20.3`, nothing else, so it is also safe as the name of a folder.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u32; 3]);

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|part| {
            let plain = part.bytes().all(|b| b.is_ascii_digit());
            let short = part == "0" || !part.starts_with('0');
            (plain && short).then(|| part.parse().ok())?
        });
        let version = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(Self(version))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    files: BTreeMap<String, Download>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Download {
    /// In the release on GitHub.
    pub name: String,
    pub size: u32,
    pub sha256: String,
}

impl Release {
    /// What this computer needs, if the release has it.
    pub fn download(&self) -> Option<&Download> {
        let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        self.files.get(&platform)
    }

    pub fn url(&self, file: &Download) -> String {
        let base = crate::releases_url();
        format!("{base}/download/v{}/{}", self.version, file.name)
    }

    /// For people.
    pub fn page(&self) -> String {
        format!("{}/tag/v{}", crate::releases_url(), self.version)
    }
}

/// Reads an `update.json` with the signature that came along.
pub fn read(json: &[u8], signature: &[u8]) -> Result<Release, String> {
    let key = VerifyingKey::from_public_key_pem(KEY).map_err(|error| error.to_string())?;
    read_with(&key, json, signature)
}

fn read_with(key: &VerifyingKey, json: &[u8], signature: &[u8]) -> Result<Release, String> {
    #[derive(Deserialize)]
    struct Text {
        version: String,
        files: BTreeMap<String, Download>,
    }
    let genuine = Signature::from_slice(signature)
        .is_ok_and(|signature| key.verify_strict(json, &signature).is_ok());
    if !genuine {
        return Err("The list of files has no valid signature.".into());
    }
    let wrong = || "The list of files can't be read.".to_string();
    let text: Text = serde_json::from_slice(json).map_err(|_| wrong())?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if text
        .files
        .values()
        .any(|file| !file.name.chars().all(plain))
    {
        return Err(wrong());
    }
    Ok(Release {
        version: Version::parse(&text.version).ok_or_else(wrong)?,
        files: text.files,
    })
}

/// Whether the file at `path` is the one that was released.
pub fn check_file(path: &Path, expected: &Download) -> Result<(), String> {
    let mut file = File::open(path).map_err(|error| error.to_string())?;
    check(&mut file, expected)
}

pub(crate) fn check(file: &mut File, expected: &Download) -> Result<(), String> {
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut buffer = vec![0; 1 << 20];
    loop {
        match file.read(&mut buffer).map_err(|error| error.to_string())? {
            0 => break,
            count => {
                hash.update(&buffer[..count]);
                size += count as u64;
            }
        }
    }
    let found: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if size == u64::from(expected.size) && found.eq_ignore_ascii_case(&expected.sha256) {
        Ok(())
    } else {
        Err("The download is not the file that was released.".into())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const JSON: &str = r#"{"version": "0.2.0", "files": {
        "linux-x86_64": {"name": "solene-linux-x86_64.tar.zst", "size": 3, "sha256": "aa"}}}"#;

    fn signed(json: &str) -> Result<Release, String> {
        let key = SigningKey::from_bytes(&[7; 32]);
        let signature = key.sign(json.as_bytes()).to_bytes();
        read_with(&key.verifying_key(), json.as_bytes(), &signature)
    }

    #[test]
    fn versions_have_three_numbers_and_an_order() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("0.10.0") > version("0.9.12"));
        assert_eq!(version("1.2.3").to_string(), "1.2.3");
        for odd in ["1.2", "1.2.3.4", "1.2.x", "1.2.+3", "01.2.3", "../../a", ""] {
            assert_eq!(Version::parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_release_needs_the_signature_of_its_own_text() {
        let release = signed(JSON).unwrap();
        assert_eq!(release.version.to_string(), "0.2.0");
        let key = SigningKey::from_bytes(&[7; 32]);
        let signature = key.sign(JSON.as_bytes()).to_bytes();
        let other = JSON.replace("0.2.0", "0.3.0");
        assert!(read_with(&key.verifying_key(), other.as_bytes(), &signature).is_err());
        assert!(read_with(&key.verifying_key(), JSON.as_bytes(), b"").is_err());
        // The key in this build is another one.
        assert!(
            read(JSON.as_bytes(), &signature)
                .unwrap_err()
                .contains("signature")
        );
    }

    #[test]
    fn a_signed_list_with_odd_names_is_refused() {
        assert!(signed(&JSON.replace("solene-linux", "../solene")).is_err());
        assert!(signed(&JSON.replace("0.2.0", "latest")).is_err());
    }

    #[test]
    fn the_key_of_the_releases_can_be_read() {
        assert!(VerifyingKey::from_public_key_pem(KEY).is_ok());
    }

    #[test]
    fn a_changed_file_is_noticed() {
        let path = std::env::temp_dir().join(format!("solene-check-{}", std::process::id()));
        std::fs::write(&path, "abc").unwrap();
        let mut expected = Download {
            name: "a".into(),
            size: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert_eq!(check_file(&path, &expected), Ok(()));
        expected.size = 4;
        assert!(check_file(&path, &expected).is_err());
        expected.size = 3;
        std::fs::write(&path, "abd").unwrap();
        assert!(check_file(&path, &expected).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
