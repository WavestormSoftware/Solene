//! Starting other programs of the desktop.

use std::process::{Command, Stdio};

/// Start a program that outlives the call, and clean up after it.
///
/// Tests press every button. Theirs start nothing: they would open pages and
/// windows on the desktop of whoever runs them.
pub(crate) fn start(command: &mut Command) -> std::io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let mut child = command.stdin(Stdio::null()).spawn()?;
    let _ = std::thread::Builder::new()
        .name("solene-child-reaper".into())
        .spawn(move || child.wait());
    Ok(())
}

/// What opens a file or link with the program that is set for it.
#[cfg(not(windows))]
pub(crate) const OPENER: (&str, &[&str]) = ("xdg-open", &[]);
#[cfg(windows)]
pub(crate) const OPENER: (&str, &[&str]) = ("rundll32.exe", &["url.dll,FileProtocolHandler"]);

/// Hand a file or link to the program that the desktop has for it. The caller
/// checks that it is an absolute path or has a scheme, so it is never an option.
pub(crate) fn open(what: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    let (program, arguments) = OPENER;
    let mut command = Command::new(program);
    // Windows can't replace the folder of Solene while a program works in it.
    if let Some(home) = solene_core::dirs::home() {
        command.current_dir(home);
    }
    start(command.args(arguments).arg(what))
}
