//! Asking for and becoming the default browser: through the xdg tools, and in
//! the settings of Windows.

use super::Cmd;
use solene_core::write_atomic;
use std::io;
use std::path::{Path, PathBuf};

pub const DESKTOP_FILE: &str = "solene.desktop";

const MIME_TYPES: &[&str] = &[
    "x-scheme-handler/http",
    "x-scheme-handler/https",
    "text/html",
    "application/xhtml+xml",
];

pub fn is_default_query() -> Cmd {
    Cmd::new("xdg-settings", ["get", "default-web-browser"])
}

/// Whether the answer to [`is_default_query`] names Solene.
pub fn is_default_reply(reply: &str) -> bool {
    reply.trim() == DESKTOP_FILE
}

/// Commands to run in order, after [`install_desktop_entry`]. Some desktops
/// ignore one of the tools, so a failure of one is no reason to stop.
pub fn set_default() -> Vec<Cmd> {
    let mut mime = Cmd::new("xdg-mime", ["default", DESKTOP_FILE]);
    mime.args
        .extend(MIME_TYPES.iter().map(|kind| kind.to_string()));
    vec![
        Cmd::new("xdg-settings", ["set", "default-web-browser", DESKTOP_FILE]),
        mime,
    ]
}

/// `None` when this computer doesn't say.
#[cfg(not(windows))]
pub fn is_default() -> Option<bool> {
    let reply = is_default_query().run().ok()?;
    Some(is_default_reply(&reply))
}

#[cfg(windows)]
pub fn is_default() -> Option<bool> {
    super::windows::is_default()
}

/// Makes Solene the default browser, or says what the user has to do. `exec`
/// is the program to start, `None` when a package brought its own launcher.
#[cfg(not(windows))]
pub fn ask_to_be_default(exec: Option<&Path>) -> Result<(), String> {
    if let Some(exec) = exec {
        let dir = applications_dir().ok_or("There is no home folder.")?;
        install_desktop_entry(&dir, exec).map_err(|error| error.to_string())?;
    }
    let ran = set_default()
        .iter()
        .map(|command| command.run().is_ok())
        .fold(false, |any, ok| any | ok);
    // Some desktops write the choice a moment later.
    std::thread::sleep(std::time::Duration::from_millis(300));
    if ran && is_default() == Some(true) {
        Ok(())
    } else {
        Err("Choose it in the settings of your desktop.".into())
    }
}

/// Only the user can choose a browser on Windows, so this opens the page for it.
#[cfg(windows)]
pub fn ask_to_be_default(_: Option<&Path>) -> Result<(), String> {
    let page = "ms-settings:defaultapps?registeredAppUser=Solene";
    std::process::Command::new("explorer.exe")
        .arg(page)
        .spawn()
        .map_err(|error| error.to_string())?;
    Err("Choose it in the Windows settings that open now.".into())
}

/// `$XDG_DATA_HOME/applications`, normally `~/.local/share/applications`.
pub fn applications_dir() -> Option<PathBuf> {
    Some(solene_core::dirs::data()?.join("applications"))
}

/// The launcher file for a browser binary at `exec`.
pub fn desktop_entry(exec: &Path) -> io::Result<String> {
    let program = exec
        .to_str()
        .filter(|path| !path.contains(|c: char| c.is_control() || c == '='))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the program path has unusual characters",
            )
        })?;
    let quoted = quote_exec(program);
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Solene\n\
         GenericName=Web Browser\n\
         Comment=Browse the web\n\
         Exec={quoted} %U\n\
         Icon=solene\n\
         Terminal=false\n\
         Categories=Network;WebBrowser;\n\
         MimeType={};\n\
         StartupNotify=true\n\
         Actions=new-private-window;\n\
         \n\
         [Desktop Action new-private-window]\n\
         Name=New Private Window\n\
         Exec={quoted} --private\n",
        MIME_TYPES.join(";"),
    ))
}

/// Quotes one argument. The entry format unescapes strings first and the
/// quoted argument after that, so a backslash is doubled twice.
fn quote_exec(program: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+".contains(c);
    if program.chars().all(plain) {
        return program.to_string();
    }
    let mut out = String::from("\"");
    for c in program.chars() {
        match c {
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Writes the launcher if it is missing or different. Returns its path.
pub fn install_desktop_entry(dir: &Path, exec: &Path) -> io::Result<PathBuf> {
    let path = dir.join(DESKTOP_FILE);
    let entry = desktop_entry(exec)?;
    if std::fs::read_to_string(&path).ok().as_deref() != Some(entry.as_str()) {
        write_atomic(&path, entry.as_bytes())?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::TempDir;

    #[test]
    fn entry_names_the_binary() {
        let entry = desktop_entry(Path::new("/usr/bin/solene")).unwrap();
        assert!(entry.contains("\nExec=/usr/bin/solene %U\n"));
        assert!(entry.contains("MimeType=x-scheme-handler/http;x-scheme-handler/https;"));
        let odd = desktop_entry(Path::new("/home/a b/$x/100%/so\\lene")).unwrap();
        assert!(
            odd.contains("\nExec=\"/home/a b/\\\\$x/100%%/so\\\\\\\\lene\" %U\n"),
            "{odd}"
        );
        assert!(desktop_entry(Path::new("/a\nExec=evil")).is_err());
    }

    #[test]
    fn commands() {
        assert!(is_default_reply("solene.desktop\n") && !is_default_reply("other.desktop\n"));
        let commands = set_default();
        assert_eq!(
            commands[0].args,
            ["set", "default-web-browser", "solene.desktop"]
        );
        assert_eq!(
            commands[1].args[..3],
            ["default", "solene.desktop", "x-scheme-handler/http"]
        );
    }

    #[test]
    fn installs_once() {
        let dir = TempDir::new("desktop");
        let target = dir.path().join("applications");
        let path = install_desktop_entry(&target, Path::new("/usr/bin/solene")).unwrap();
        let first = std::fs::metadata(&path).unwrap().modified().unwrap();
        install_desktop_entry(&target, Path::new("/usr/bin/solene")).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), first);
    }
}
