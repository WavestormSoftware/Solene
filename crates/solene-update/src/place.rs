use std::fs::File;
use std::path::{Path, PathBuf};

use crate::{Download, Version};

/// How this copy of Solene came on the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    /// `install.sh`: a folder per version, and a link to the one in use.
    Versions { home: PathBuf },
    /// The Windows installer.
    Setup,
    /// A package manager, or a folder somebody unpacked. It brings new versions
    /// itself.
    Package(String),
}

/// A Solene that was released, so not one that was just compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// Has `bin`, `share` and a file named `package`.
    root: PathBuf,
    pub way: Way,
}

impl Installed {
    pub fn find() -> Option<Self> {
        let program = std::env::current_exe().ok()?;
        // Links lead here only on Linux. On Windows this would give a `\\?\` path,
        // in which the engine's forward slashes don't work.
        let program = match program.canonicalize() {
            Ok(real) if cfg!(not(windows)) => real,
            _ => program,
        };
        Self::around(&program)
    }

    pub(crate) fn around(program: &Path) -> Option<Self> {
        let root = program.parent()?.parent()?;
        let package = std::fs::read_to_string(root.join("package")).ok()?;
        let way = match package.trim() {
            "windows" => Way::Setup,
            "portable" => match versions_home(root) {
                Some(home) => Way::Versions { home },
                None => Way::Package("portable".into()),
            },
            other => Way::Package(other.into()),
        };
        let root = root.to_path_buf();
        Some(Self { root, way })
    }

    /// The folder with the programs of the page engine.
    pub fn engine(&self) -> PathBuf {
        let name = if cfg!(windows) { "bin" } else { "libexec" };
        self.root.join(name)
    }

    /// What starts Solene, also after the next update.
    pub fn launcher(&self) -> PathBuf {
        match &self.way {
            Way::Versions { home } => home.join("current/bin/solene"),
            Way::Setup => self.root.join("bin/solene.exe"),
            Way::Package(_) => self.root.join("bin/solene"),
        }
    }

    pub fn updates_itself(&self) -> bool {
        !matches!(self.way, Way::Package(_))
    }

    /// Hold this as long as Solene runs: no update removes its files then.
    /// Also removes what older versions left behind.
    pub fn hold(&self) -> Option<File> {
        let held = File::open(self.root.join("package")).ok()?;
        held.lock_shared().ok()?;
        #[cfg(unix)]
        if let Way::Versions { home } = &self.way
            && let Ok(_lock) = lock(&self.updates(home))
        {
            crate::versions::remove_old(home);
        }
        Some(held)
    }

    /// An empty folder for the download of `version`. Anything that was there
    /// is gone.
    pub fn make_room(&self, updates: &Path, version: Version) -> std::io::Result<Room> {
        let folder = self.updates(updates);
        let _lock = lock(&folder)?;
        match std::fs::remove_dir_all(&folder) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        std::fs::create_dir_all(&folder)?;
        let file = self.downloaded(updates, version);
        Ok(Room { file, _lock })
    }

    /// `updates` is a folder of the user, for an installer that waits there.
    fn updates(&self, updates: &Path) -> PathBuf {
        match &self.way {
            // On the disk where it has to go.
            Way::Versions { home } => home.join("download"),
            _ => updates.to_path_buf(),
        }
    }

    pub fn downloaded(&self, updates: &Path, version: Version) -> PathBuf {
        let end = if cfg!(windows) {
            "-setup.exe"
        } else {
            ".tar.zst"
        };
        self.updates(updates).join(format!("solene-{version}{end}"))
    }

    /// Whether `version` only waits for a restart.
    pub fn has(&self, updates: &Path, version: Version, expected: &Download) -> bool {
        match &self.way {
            Way::Versions { home } => home
                .join("current")
                .read_link()
                .is_ok_and(|to| to.file_name() == Some(version.to_string().as_ref())),
            Way::Setup => crate::check_file(&self.downloaded(updates, version), expected).is_ok(),
            Way::Package(_) => false,
        }
    }

    /// Checks the download and puts it in place, next to the version that
    /// runs. On Windows that has to wait for [`crate::finish`].
    pub fn install(
        &self,
        room: &Room,
        version: Version,
        expected: &Download,
    ) -> Result<(), String> {
        match &self.way {
            #[cfg(unix)]
            Way::Versions { home } => crate::versions::install(home, &room.file, version, expected),
            _ => {
                let _ = version;
                crate::check_file(&room.file, expected)
            }
        }
    }
}

/// Where a download goes. While this exists, no other Solene of this user
/// downloads, installs or cleans up.
#[derive(Debug)]
pub struct Room {
    pub file: PathBuf,
    _lock: File,
}

fn lock(folder: &Path) -> std::io::Result<File> {
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = File::create(folder.with_extension("lock"))?;
    let busy = "Another Solene is installing an update.";
    file.try_lock().map_err(|_| std::io::Error::other(busy))?;
    Ok(file)
}

/// `root` is `home/versions/0.1.0` and `home/current` is a link.
fn versions_home(root: &Path) -> Option<PathBuf> {
    let versions = root.parent()?;
    let home = versions.parent()?;
    let named = versions.file_name()? == "versions";
    (named && home.join("current").is_symlink()).then(|| home.to_path_buf())
}
