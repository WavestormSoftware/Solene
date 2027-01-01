//! Paper printers, through the `lp` commands that every desktop has.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Printers {
    pub(super) names: Vec<String>,
    pub(super) usual: Option<String>,
}

/// Asks the print service. Slow when it doesn't answer, so never on the
/// window's thread.
pub(super) fn find() -> Printers {
    if cfg!(test) {
        return Printers::default();
    }
    let ask = |flag: &str| {
        Command::new("lpstat")
            .arg(flag)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success())
            .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
            .unwrap_or_default()
    };
    read(&ask("-e"), &ask("-d"))
}

fn read(names: &str, usual: &str) -> Printers {
    let names: Vec<String> = names
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.contains(char::is_whitespace))
        .map(str::to_string)
        .collect();
    let usual = usual
        .rsplit_once(": ")
        .map(|(_, name)| name.trim().to_string())
        .filter(|name| names.contains(name))
        .or_else(|| names.first().cloned());
    Printers { names, usual }
}

/// What `lp` is told. Every value has its own argument, so no name can turn
/// into a flag.
fn arguments(printer: &str, media: &str, title: &str, file: &Path) -> Vec<String> {
    let media = format!("media={media}");
    let file = file.to_string_lossy();
    ["-d", printer, "-o", &media, "-t", title, "--", &file]
        .map(str::to_string)
        .to_vec()
}

pub(super) fn send(printer: &str, media: &str, title: &str, file: &Path) -> Result<(), String> {
    let arguments = arguments(printer, media, title, file);
    // A test must never reach a printer.
    if cfg!(test) {
        return Ok(());
    }
    let out = Command::new("lp")
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&out.stderr);
    Err(error.lines().next().unwrap_or("lp failed").to_string())
}

/// A folder that only you can read, for the file on its way to the printer.
pub(super) struct Spool(PathBuf);

impl Spool {
    pub(super) fn new() -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .unwrap_or_else(std::env::temp_dir);
        let name = format!(
            "solene-print-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let folder = base.join(name);
        #[allow(
            unused_mut,
            reason = "only Unix has modes; the folder of Windows is private already"
        )]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&folder)?;
        Ok(Self(folder))
    }

    pub(super) fn file(&self) -> PathBuf {
        self.0.join("page.pdf")
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.file());
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printers_are_read_from_lpstat() {
        let found = read(
            "Office\nHome_Laser\n\n",
            "system default destination: Home_Laser\n",
        );
        assert_eq!(found.names, ["Office", "Home_Laser"]);
        assert_eq!(found.usual.as_deref(), Some("Home_Laser"));
        let found = read("Office\n", "no system default destination\n");
        assert_eq!(found.usual.as_deref(), Some("Office"));
        assert_eq!(read("", "").usual, None);
    }

    #[test]
    fn a_title_stays_a_title() {
        assert_eq!(
            arguments("Office", "A4", "-d Other", Path::new("/run/x/page.pdf")),
            [
                "-d",
                "Office",
                "-o",
                "media=A4",
                "-t",
                "-d Other",
                "--",
                "/run/x/page.pdf"
            ]
        );
    }

    #[test]
    fn the_spool_is_private_and_leaves_nothing() {
        let spool = Spool::new().unwrap();
        let folder = spool.0.clone();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        std::fs::write(spool.file(), b"%PDF").unwrap();
        drop(spool);
        assert!(!folder.exists());
    }
}
