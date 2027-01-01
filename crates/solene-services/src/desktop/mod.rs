//! The desktop around the browser: default browser, proxy, which desktop.

mod default_browser;
mod proxy;
#[cfg(windows)]
pub(crate) mod windows;

pub use default_browser::{
    DESKTOP_FILE, applications_dir, ask_to_be_default, desktop_entry, install_desktop_entry,
    is_default, is_default_query, is_default_reply, set_default,
};
pub use proxy::{
    Proxy, ProxySettings, SystemProxy, gnome_proxy_query, parse_gnome_proxy, parse_kde_proxy,
    parse_windows_proxy, proxy_from_env, system_proxy,
};

use std::io;
use std::process::{Command, Stdio};

/// A program to run, kept as data so that it can be shown and tested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: &'static str,
    pub args: Vec<String>,
}

impl Cmd {
    pub(super) fn new<const N: usize>(program: &'static str, args: [&str; N]) -> Self {
        Self {
            program,
            args: args.map(String::from).to_vec(),
        }
    }

    /// Runs without a shell and returns what it printed.
    pub fn run(&self) -> io::Result<String> {
        let output = Command::new(self.program)
            .args(&self.args)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", self.program)))?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr);
            return Err(io::Error::other(format!(
                "{}: {}",
                self.program,
                detail.trim()
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Desktop {
    Gnome,
    Kde,
    Xfce,
    Cinnamon,
    Mate,
    Lxqt,
    Budgie,
    Cosmic,
    Hyprland,
    Sway,
    Niri,
    Other,
}

impl Desktop {
    /// Reads `XDG_CURRENT_DESKTOP`, such as `ubuntu:GNOME`.
    pub fn parse(value: &str) -> Self {
        value
            .split(':')
            .find_map(|name| {
                Some(match name.trim().to_ascii_lowercase().as_str() {
                    // Budgie calls itself `Budgie:GNOME`, the first name wins.
                    "budgie" | "budgie-desktop" => Self::Budgie,
                    "gnome" | "gnome-classic" | "unity" | "pantheon" => Self::Gnome,
                    "kde" => Self::Kde,
                    "xfce" => Self::Xfce,
                    "x-cinnamon" | "cinnamon" => Self::Cinnamon,
                    "mate" => Self::Mate,
                    "lxqt" => Self::Lxqt,
                    "cosmic" => Self::Cosmic,
                    "hyprland" => Self::Hyprland,
                    "sway" => Self::Sway,
                    "niri" => Self::Niri,
                    _ => return None,
                })
            })
            .unwrap_or(Self::Other)
    }

    pub fn current() -> Self {
        Self::parse(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
    }

    /// Whether the desktop keeps its proxy in the GNOME settings.
    pub fn uses_gnome_settings(self) -> bool {
        matches!(
            self,
            Self::Gnome | Self::Cinnamon | Self::Mate | Self::Budgie
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_names() {
        assert_eq!(Desktop::parse("ubuntu:GNOME"), Desktop::Gnome);
        assert_eq!(Desktop::parse("Budgie:GNOME"), Desktop::Budgie);
        assert_eq!(Desktop::parse("KDE"), Desktop::Kde);
        assert_eq!(Desktop::parse(""), Desktop::Other);
        assert!(Desktop::parse("X-Cinnamon").uses_gnome_settings());
    }

    #[test]
    fn running_reports_failures() {
        assert_eq!(
            Cmd::new("echo", ["a b", "$HOME"]).run().unwrap(),
            "a b $HOME\n"
        );
        assert!(Cmd::new("false", []).run().is_err());
        let missing = Cmd::new("solene-no-such-program", []).run().unwrap_err();
        assert!(missing.to_string().starts_with("solene-no-such-program"));
    }
}
