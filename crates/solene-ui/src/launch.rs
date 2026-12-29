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

/// Hand a file or link to the program that the desktop has for it. The caller
/// checks that it starts with `/` or a scheme, so it is never an option.
pub(crate) fn open(what: impl AsRef<std::ffi::OsStr>) -> std::io::Result<()> {
    start(Command::new("xdg-open").arg(what))
}
