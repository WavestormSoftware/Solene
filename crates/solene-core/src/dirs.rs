//! Your folders. Linux names them through the XDG variables. Windows has its
//! own, and the XDG ones win there too, which tests and throwaway profiles use.

use std::path::PathBuf;

fn folder(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

pub fn home() -> Option<PathBuf> {
    folder("HOME").or_else(|| folder("USERPROFILE").filter(|_| cfg!(windows)))
}

fn place(xdg: &str, windows: &str, below_home: &str) -> Option<PathBuf> {
    folder(xdg)
        .or_else(|| folder(windows).filter(|_| cfg!(windows)))
        .or_else(|| Some(home()?.join(below_home)))
}

/// Settings: `~/.config`, or `AppData\Roaming`.
pub fn config() -> Option<PathBuf> {
    place("XDG_CONFIG_HOME", "APPDATA", ".config")
}

/// Everything else that stays: `~/.local/share`, or `AppData\Local`.
pub fn data() -> Option<PathBuf> {
    place("XDG_DATA_HOME", "LOCALAPPDATA", ".local/share")
}

/// What can be made again: `~/.cache`, or `AppData\Local`.
pub fn cache() -> Option<PathBuf> {
    place("XDG_CACHE_HOME", "LOCALAPPDATA", ".cache")
}
