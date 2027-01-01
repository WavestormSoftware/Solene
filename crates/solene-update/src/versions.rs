//! `home/versions/0.1.0/…` and a link `home/current`. Changing the link is the
//! whole update, so there is no moment without a working Solene, and a Solene
//! that runs keeps its own files.

use std::fs::{self, File};
use std::io::{Error, ErrorKind, Seek};
use std::path::{Path, PathBuf};

use crate::{Download, Version};

pub(crate) fn install(
    home: &Path,
    archive: &Path,
    version: Version,
    expected: &Download,
) -> Result<(), String> {
    // The same open file is checked and unpacked.
    let mut file = File::open(archive).map_err(|error| error.to_string())?;
    crate::release::check(&mut file, expected)?;
    let unpacked = unpack(home, &mut file, version).map_err(|error| error.to_string());
    let _ = fs::remove_dir_all(new_folder(home));
    unpacked?;
    let _ = fs::remove_file(archive);
    Ok(())
}

fn new_folder(home: &Path) -> PathBuf {
    home.join("new")
}

fn unpack(home: &Path, file: &mut File, version: Version) -> std::io::Result<()> {
    let new = new_folder(home);
    if new.exists() {
        fs::remove_dir_all(&new)?;
    }
    fs::create_dir_all(&new)?;
    file.rewind()?;
    tar::Archive::new(zstd::Decoder::new(file)?).unpack(&new)?;
    let tree = new.join("solene");
    if !tree.join("bin/solene").is_file() || !tree.join("package").is_file() {
        let missing = "The download has no Solene in it.";
        return Err(Error::new(ErrorKind::InvalidData, missing));
    }
    // A power cut must not leave the link pointing at half a Solene.
    let synced = std::process::Command::new("sync")
        .arg("-f")
        .arg(&tree)
        .status()?;
    if !synced.success() {
        return Err(Error::other("The files can't be written to the disk."));
    }

    let name = format!("versions/{version}");
    let target = home.join(&name);
    if target.exists() && !remove_unused(&target) {
        return Err(Error::other("That version is running already."));
    }
    fs::rename(&tree, &target)?;
    let link = new.join("current");
    std::os::unix::fs::symlink(&name, &link)?;
    fs::rename(&link, home.join("current"))
}

/// Removes every version that is neither in use nor the one to start next. Only
/// with the lock of [`crate::Room`]: an install in another process moves both.
pub(crate) fn remove_old(home: &Path) {
    let Ok(current) = home.join("current").canonicalize() else {
        return;
    };
    for entry in fs::read_dir(home.join("versions")).into_iter().flatten() {
        let Ok(path) = entry.map(|entry| entry.path()) else {
            continue;
        };
        if path.canonicalize().is_ok_and(|path| path != current) {
            remove_unused(&path);
        }
    }
}

/// A running Solene holds its `package` file, see [`crate::Installed::hold`].
fn remove_unused(version: &Path) -> bool {
    let held = File::open(version.join("package"));
    if held.as_ref().is_ok_and(|file| file.try_lock().is_err()) {
        return false;
    }
    fs::remove_dir_all(version).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Installed, Way};
    use sha2::{Digest, Sha256};

    struct Home(PathBuf);

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Home {
        fn new(name: &str) -> Self {
            let name = format!("solene-versions-{name}-{}", std::process::id());
            let home = Self(std::env::temp_dir().canonicalize().unwrap().join(name));
            let _ = fs::remove_dir_all(&home.0);
            let bin = home.0.join("versions/0.1.0/bin");
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join("solene"), "0.1.0").unwrap();
            fs::write(home.0.join("versions/0.1.0/package"), "portable\n").unwrap();
            std::os::unix::fs::symlink("versions/0.1.0", home.0.join("current")).unwrap();
            home
        }

        fn installed(&self) -> Installed {
            let program = self.0.join("current/bin/solene").canonicalize().unwrap();
            Installed::around(&program).unwrap()
        }

        fn archive(&self, version: &str, with_program: bool) -> (PathBuf, Download) {
            let mut tar = tar::Builder::new(Vec::new());
            let mut add = |path: &str, text: &str| {
                let mut header = tar::Header::new_gnu();
                header.set_size(text.len() as u64);
                header.set_mode(0o755);
                tar.append_data(&mut header, path, text.as_bytes()).unwrap();
            };
            add("solene/package", "portable\n");
            if with_program {
                add("solene/bin/solene", version);
            }
            let bytes = zstd::encode_all(&tar.into_inner().unwrap()[..], 1).unwrap();
            let path = self.0.join(format!("{version}.tar.zst"));
            fs::write(&path, &bytes).unwrap();
            let hash = Sha256::digest(&bytes);
            let expected = Download {
                name: "a".into(),
                size: bytes.len() as u32,
                sha256: hash.iter().map(|b| format!("{b:02x}")).collect(),
            };
            (path, expected)
        }

        fn starts(&self) -> String {
            fs::read_to_string(self.0.join("current/bin/solene")).unwrap()
        }
    }

    #[test]
    fn an_update_changes_the_link_and_waits_with_cleaning_up() {
        let home = Home::new("link");
        let old = home.installed();
        assert_eq!(
            old.way,
            Way::Versions {
                home: home.0.clone()
            }
        );
        let running = old.hold().unwrap();
        for version in ["0.2.0", "0.3.0"] {
            let (file, expected) = home.archive(version, true);
            let parsed = Version::parse(version).unwrap();
            let room = old.make_room(&home.0, parsed).unwrap();
            fs::copy(&file, &room.file).unwrap();
            // One at a time, and nobody cleans up in between.
            assert!(old.make_room(&home.0, parsed).is_err());
            let second = old.hold().unwrap();
            old.install(&room, parsed, &expected).unwrap();
            drop(second);
            assert_eq!(home.starts(), version);
            assert!(!room.file.exists() && !home.0.join("new").exists());
        }
        let _new = home.installed().hold().unwrap();
        // The one that runs is there, the one that nobody used is not.
        assert!(home.0.join("versions/0.1.0/bin/solene").exists());
        assert!(!home.0.join("versions/0.2.0").exists());
        drop(running);
        let _running = home.installed().hold().unwrap();
        assert!(!home.0.join("versions/0.1.0").exists());
        assert!(old.launcher().exists());
    }

    #[test]
    fn a_bad_download_changes_nothing() {
        let home = Home::new("bad");
        let installed = home.installed();
        let version = Version::parse("0.2.0").unwrap();
        let (file, mut expected) = home.archive("0.2.0", true);
        expected.sha256 = "00".repeat(32);
        let room = installed.make_room(&home.0, version).unwrap();
        fs::copy(&file, &room.file).unwrap();
        assert!(installed.install(&room, version, &expected).is_err());
        let (file, expected) = home.archive("0.2.0", false);
        fs::copy(&file, &room.file).unwrap();
        assert!(installed.install(&room, version, &expected).is_err());
        assert_eq!(home.starts(), "0.1.0");
        assert!(!home.0.join("new").exists() && !home.0.join("versions/0.2.0").exists());
    }

    #[test]
    fn a_folder_without_the_link_is_left_to_its_owner() {
        let home = Home::new("unpacked");
        fs::remove_file(home.0.join("current")).unwrap();
        let program = home.0.join("versions/0.1.0/bin/solene");
        let found = Installed::around(&program).unwrap();
        assert!(!found.updates_itself());
        assert_eq!(Installed::around(Path::new("/nowhere/bin/solene")), None);
    }
}
