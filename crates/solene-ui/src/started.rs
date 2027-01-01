//! What Solene was started with. Only one Solene runs for a profile: a later
//! one hands its address to the first and goes away.

use std::path::{Path, PathBuf};

use rune::{LaunchArgs, Tx};

use crate::shell::Shell;

const SCHEMES: [&str; 5] = ["http://", "https://", "about:", "data:", "file://"];
const PAGES: [&str; 5] = ["htm", "html", "xhtml", "svg", "pdf"];

/// Whether the arguments may be followed. Windows puts a link into a line of text,
/// so one with a quote in it could add options. `--link` stands before such a
/// link and allows nothing else.
pub fn are_safe(args: &[String]) -> bool {
    args.iter().all(|arg| arg != "--link") || (args.len() == 2 && args[0] == "--link")
}

/// The pages that the arguments ask for. `folder` is where relative paths start.
pub fn addresses_from_args(
    args: impl IntoIterator<Item = String>,
    folder: Option<&Path>,
) -> Vec<String> {
    let mut args = args.into_iter();
    let mut found = Vec::new();
    while let Some(arg) = args.next() {
        let value = match arg.strip_prefix("--url=") {
            Some(value) => Some(value.to_string()),
            None if arg == "--url" => args.next(),
            None => None,
        };
        if let Some(value) = value.map(|value| value.trim().to_string()) {
            if !value.is_empty() {
                found.push(page_file(&value, folder).unwrap_or(value));
            }
        } else if has_scheme(&arg) {
            found.push(arg);
        } else {
            found.extend(page_file(&arg, folder));
        }
    }
    found
}

fn has_scheme(text: &str) -> bool {
    SCHEMES.iter().any(|scheme| {
        let start = text.as_bytes().get(..scheme.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(scheme.as_bytes()))
    })
}

/// The address of a page on this computer, if `text` is the path of one.
fn page_file(text: &str, folder: Option<&Path>) -> Option<String> {
    let path = PathBuf::from(text);
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !PAGES.contains(&extension.as_str()) {
        return None;
    }
    let path = folder.map_or(path.clone(), |folder| folder.join(&path));
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    url::Url::from_file_path(path).ok().map(Into::into)
}

/// Another Solene was started for this profile.
pub(crate) fn again(shell: &mut Shell, launch: LaunchArgs, tx: &mut Tx) {
    let args = launch.args().iter();
    let args = args.filter_map(|arg| arg.to_str().map(str::to_string));
    let args: Vec<String> = args.collect();
    let addresses = if are_safe(&args) {
        addresses_from_args(args, launch.cwd())
    } else {
        Vec::new()
    };
    let (key, state) = shell.front_with_tabs();
    state.pending_addresses.extend(addresses);
    tx.focus_window(key.to_string());
    tx.wake_after(std::time::Duration::ZERO);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(args: &[&str], folder: Option<&Path>) -> Vec<String> {
        addresses_from_args(args.iter().map(|arg| arg.to_string()), folder)
    }

    #[test]
    fn an_address_comes_in_several_forms() {
        for args in [
            &["--url", "https://a.test/"][..],
            &["--url=https://a.test/"],
            &["--link", "https://a.test/"],
            &["--config", "x.toml", "https://a.test/"],
        ] {
            assert_eq!(found(args, None), ["https://a.test/"]);
        }
        let two = ["Https://a.test/", "--mock", "http://b.test/"];
        assert_eq!(found(&two, None), ["Https://a.test/", "http://b.test/"]);
        assert!(found(&["--mock", "--url", " "], None).is_empty());
    }

    #[test]
    fn a_link_from_windows_brings_no_options() {
        let safe =
            |args: &[&str]| are_safe(&args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>());
        assert!(safe(&["--link", "https://a.test/"]));
        assert!(safe(&["--profile-dir", "/p", "https://a.test/"]));
        assert!(!safe(&["--link", "https://a.test/", "--profile-dir", "/p"]));
        assert!(!safe(&["--snap", "x.png", "--link", "https://a.test/"]));
    }

    #[test]
    fn a_page_on_this_computer_becomes_an_address() {
        let folder = std::env::temp_dir().join(format!("solene-started-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a page.html");
        std::fs::write(&file, "x").unwrap();
        let expected = url::Url::from_file_path(&file).unwrap().to_string();
        assert_eq!(found(&["a page.html"], Some(&folder)), [expected.as_str()]);
        assert_eq!(found(&["--link", file.to_str().unwrap()], None), [expected]);
        assert!(found(&["gone.html"], Some(&folder)).is_empty());
        assert!(found(&["a page.html"], None).is_empty());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
