//! What Solene was started with. Only one Solene runs for a profile: a later
//! one hands its address to the first and goes away.

use std::path::{Path, PathBuf};

use rune::{LaunchArgs, Tx};

use crate::shell::Shell;

const SCHEMES: [&str; 5] = ["http://", "https://", "about:", "data:", "file://"];
const PAGES: [&str; 5] = ["htm", "html", "xhtml", "svg", "pdf"];

/// The page that the arguments ask for. `folder` is where relative paths start.
pub fn address_from_args(
    args: impl IntoIterator<Item = String>,
    folder: Option<&Path>,
) -> Option<String> {
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let value = match arg.strip_prefix("--url=") {
            Some(value) => Some(value.to_string()),
            None if arg == "--url" => args.next(),
            None => None,
        };
        if let Some(value) = value.map(|value| value.trim().to_string())
            && !value.is_empty()
        {
            return Some(page_file(&value, folder).unwrap_or(value));
        }
        if SCHEMES.iter().any(|scheme| arg.starts_with(scheme)) {
            return Some(arg);
        }
        if let Some(file) = page_file(&arg, folder) {
            return Some(file);
        }
    }
    None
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
    let address = address_from_args(args, launch.cwd());
    let (key, state) = shell.front_with_tabs();
    state.pending_addresses.extend(address);
    tx.focus_window(key.to_string());
    tx.wake_after(std::time::Duration::ZERO);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(args: &[&str], folder: Option<&Path>) -> Option<String> {
        address_from_args(args.iter().map(|arg| arg.to_string()), folder)
    }

    #[test]
    fn an_address_comes_in_several_forms() {
        for args in [
            &["--url", "https://a.test/"][..],
            &["--url=https://a.test/"],
            &["--mock", "https://a.test/"],
            &["--config", "x.toml", "https://a.test/"],
        ] {
            assert_eq!(address(args, None).as_deref(), Some("https://a.test/"));
        }
        assert_eq!(address(&["--mock", "--url", " "], None), None);
        assert_eq!(address(&[], None), None);
    }

    #[test]
    fn a_page_on_this_computer_becomes_an_address() {
        let folder = std::env::temp_dir().join(format!("solene-launch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a page.html");
        std::fs::write(&file, "x").unwrap();
        let expected = url::Url::from_file_path(&file).unwrap().to_string();
        let found = address(&["a page.html"], Some(&folder));
        assert_eq!(found.as_deref(), Some(expected.as_str()));
        let path = file.to_str().unwrap();
        assert_eq!(address(&["--url", path], None), Some(expected));
        assert_eq!(address(&["gone.html"], Some(&folder)), None);
        assert_eq!(address(&["a page.html"], None), None);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
