//! Where files go, and what they are called.

use std::io::Write;
use std::path::{Path, PathBuf};

use solene_services::filenames;

use super::calendar;
use crate::icons;
use crate::state::{Notice, State};

/// The folder for downloads: yours, else the desktop's, else `~/Downloads`.
pub(crate) fn downloads(s: &State) -> Option<PathBuf> {
    let chosen = s.config.text("downloads.folder");
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(rest) = chosen.strip_prefix("~/") {
        return Some(home?.join(rest));
    }
    if !chosen.is_empty() {
        return Some(PathBuf::from(chosen));
    }
    let home = home?;
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from);
    let named = std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|text| user_dir(&text, &home));
    Some(named.unwrap_or_else(|| home.join("Downloads")))
}

/// `XDG_DOWNLOAD_DIR="$HOME/Downloads"`
fn user_dir(text: &str, home: &Path) -> Option<PathBuf> {
    let line = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?;
    let value = line.trim().trim_matches('"').trim_end_matches('/');
    match value.strip_prefix("$HOME") {
        Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
        None => Some(PathBuf::from(value)).filter(|path| path.is_absolute()),
    }
}

/// Write a new file and never touch one that is there.
pub(super) fn write_new(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let write = || {
        std::fs::create_dir_all(dir)?;
        let (mut file, path) = filenames::create_unique(dir, name)?;
        if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
            let _ = std::fs::remove_file(&path);
            return Err(error);
        }
        Ok(path)
    };
    write().map_err(|error: std::io::Error| error.to_string())
}

/// A plain file name from the title of a page.
pub(super) fn name_of(title: &str, extension: &str) -> String {
    let clean: String = title
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            ch if ch.is_control() => ' ',
            ch => ch,
        })
        .collect();
    let mut stem = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    // 255 bytes is the most that Linux takes. This leaves room for " (12).html".
    while stem.len() > 160 {
        stem.pop();
    }
    let stem = stem.trim_matches(['.', ' ']);
    let stem = if stem.is_empty() { "Page" } else { stem };
    format!("{stem}.{extension}")
}

/// `example.com 2026-12-29 11.04.png`
pub(super) fn dated_name(host: &str, extension: &str) -> String {
    let (day, minute) = calendar::now();
    let time = calendar::time_text(minute).replace(':', ".");
    let host = if host.is_empty() { "Page" } else { host };
    name_of(&format!("{host} {} {time}", day.text()), extension)
}

/// Say that a file is there, with a way to find it.
pub(super) fn saved(s: &mut State, path: PathBuf) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let notice = Notice::new(format!("Saved {name}"))
        .icon(&icons::DOWNLOAD)
        .action("Show", move |s, tx| {
            if tx.reveal_path(&path).is_err() {
                super::problem(s, "The folder didn't open");
            }
        });
    s.notify(notice);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_become_plain_names() {
        assert_eq!(name_of("A/B: \"C\"?\n D", "html"), "A B C D.html");
        assert_eq!(name_of("../..", "pdf"), "Page.pdf");
        assert_eq!(name_of("", "png"), "Page.png");
        assert!(name_of(&"é".repeat(400), "png").len() < 170);
    }

    #[test]
    fn the_desktop_says_where_downloads_go() {
        let home = Path::new("/home/me");
        let read = |text| user_dir(text, home);
        assert_eq!(
            read("# x\nXDG_DOWNLOAD_DIR=\"$HOME/Binnen\"\n"),
            Some("/home/me/Binnen".into())
        );
        assert_eq!(
            read("XDG_DOWNLOAD_DIR=\"/data/in/\""),
            Some("/data/in".into())
        );
        assert_eq!(read("XDG_DOWNLOAD_DIR=\"in\""), None);
        assert_eq!(read("XDG_MUSIC_DIR=\"$HOME/M\""), None);
    }

    #[test]
    fn a_file_that_exists_stays_as_it_is() {
        let dir = std::env::temp_dir().join(format!("solene-files-{}", std::process::id()));
        let first = write_new(&dir, "a.txt", b"one").unwrap();
        let second = write_new(&dir, "a.txt", b"two").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(&first).unwrap(), b"one");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(write_new(Path::new("/proc/nothing"), "a", b"").is_err());
    }
}
