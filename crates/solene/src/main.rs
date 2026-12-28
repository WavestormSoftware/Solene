//! Solene browser binary: wires the engine into the Rune UI.
//!
//! `cargo xtask dev` builds with the `real` feature and runs LibWebView.
//! `cargo xtask dev --mock` (and a default `cargo build`) uses the mock engine.

#![forbid(unsafe_code)]

use std::path::PathBuf;

#[cfg(feature = "real")]
use solene_core::default_profile_dir;
use solene_core::{ConfigStore, default_config_path};
use solene_engine::Engine;

#[cfg(any(feature = "mock", not(feature = "real")))]
use solene_engine::mock::MockEngine;
#[cfg(feature = "real")]
use solene_engine::real::{RealEngine, RealEngineMode, RealEngineOptions};

fn config_path_from_args(mut args: impl Iterator<Item = String>) -> Option<PathBuf> {
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--config=") {
            if !value.trim().is_empty() {
                return Some(PathBuf::from(value));
            }
            continue;
        }
        if arg == "--config"
            && let Some(value) = args.next()
            && !value.trim().is_empty()
        {
            return Some(PathBuf::from(value));
        }
    }
    None
}

fn config_path() -> PathBuf {
    if let Ok(path) = std::env::var("SOLENE_CONFIG")
        && !path.trim().is_empty()
    {
        return PathBuf::from(path);
    }
    config_path_from_args(std::env::args().skip(1)).unwrap_or_else(default_config_path)
}

fn theme_name_from_args(mut args: impl Iterator<Item = String>) -> Option<String> {
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--theme-name=") {
            if !value.trim().is_empty() {
                return Some(value.trim().to_string());
            }
            continue;
        }
        if arg == "--theme-name"
            && let Some(value) = args.next()
            && !value.trim().is_empty()
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

fn theme_name() -> Option<String> {
    if let Ok(theme) = std::env::var("SOLENE_THEME")
        && !theme.trim().is_empty()
    {
        return Some(theme.trim().to_string());
    }
    theme_name_from_args(std::env::args().skip(1))
}

fn initial_url_from_args(mut args: impl Iterator<Item = String>) -> Option<String> {
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--url=") {
            if !value.trim().is_empty() {
                return Some(value.trim().to_string());
            }
            continue;
        }
        if arg == "--url"
            && let Some(value) = args.next()
            && !value.trim().is_empty()
        {
            return Some(value.trim().to_string());
        }
        if arg.starts_with("http://")
            || arg.starts_with("https://")
            || arg.starts_with("about:")
            || arg.starts_with("data:")
            || arg.starts_with("file://")
        {
            return Some(arg);
        }
    }
    None
}

fn initial_url() -> Option<String> {
    if let Ok(url) = std::env::var("SOLENE_URL")
        && !url.trim().is_empty()
    {
        return Some(url.trim().to_string());
    }
    initial_url_from_args(std::env::args().skip(1))
}

fn mock_requested() -> bool {
    std::env::args().skip(1).any(|arg| arg == "--mock")
}

#[cfg(any(feature = "real", test))]
fn profile_dir_from_args(mut args: impl Iterator<Item = String>) -> Option<PathBuf> {
    while let Some(arg) = args.next() {
        if let Some(value) = arg.strip_prefix("--profile-dir=") {
            if !value.trim().is_empty() {
                return Some(PathBuf::from(value));
            }
            continue;
        }
        if arg == "--profile-dir"
            && let Some(value) = args.next()
            && !value.trim().is_empty()
        {
            return Some(PathBuf::from(value));
        }
    }
    None
}

#[cfg(any(feature = "real", test))]
fn absolute_profile_path(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(path)
    }
}

#[cfg(feature = "real")]
fn profile_dir() -> PathBuf {
    if let Ok(path) = std::env::var("SOLENE_PROFILE")
        && !path.trim().is_empty()
    {
        return absolute_profile_path(PathBuf::from(path));
    }
    absolute_profile_path(
        profile_dir_from_args(std::env::args().skip(1)).unwrap_or_else(default_profile_dir),
    )
}

fn build_engine(use_mock: bool) -> Box<dyn Engine> {
    if !use_mock {
        #[cfg(feature = "real")]
        {
            let options = RealEngineOptions {
                sdk_directory: None,
                profile_directory: Some(profile_dir()),
                mode: RealEngineMode::Normal,
            };
            match RealEngine::with_options(options) {
                Ok(engine) => return Box::new(engine),
                Err(error) => {
                    eprintln!("solene: failed to start the real engine: {error}");
                    std::process::exit(1);
                }
            }
        }
    }
    #[cfg(feature = "mock")]
    {
        Box::new(MockEngine::new())
    }
    #[cfg(not(feature = "mock"))]
    {
        eprintln!("solene: this build has no mock engine; rebuild with --features mock");
        std::process::exit(1);
    }
}

fn main() {
    // Rune owns its own tooling flags (`--snap`, `--tree`, `--scene`, ...);
    // app arguments stay in extra_args().
    let engine = build_engine(mock_requested());
    let store = ConfigStore::new(config_path());
    let options = solene_ui::RunOptions {
        theme: theme_name(),
        initial_url: initial_url(),
    };
    solene_ui::run_with_options(engine, store, options);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> impl Iterator<Item = String> {
        items
            .iter()
            .map(|item| (*item).to_string())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn config_argument_accepts_both_forms_and_ignores_mock() {
        assert_eq!(
            config_path_from_args(args(&["--config", "/tmp/solene.toml", "--mock"])),
            Some(PathBuf::from("/tmp/solene.toml"))
        );
        assert_eq!(
            config_path_from_args(args(&["--mock", "--config=/tmp/solene.toml"])),
            Some(PathBuf::from("/tmp/solene.toml"))
        );
        assert_eq!(
            config_path_from_args(args(&["--mock", "--snap", "out.png"])),
            None
        );
        assert_eq!(
            config_path_from_args(args(&["--config", "", "--mock"])),
            None
        );
        assert_eq!(config_path_from_args(args(&["--config"])), None);
    }

    #[test]
    fn profile_argument_accepts_both_forms() {
        assert_eq!(
            profile_dir_from_args(args(&["--profile-dir", "/tmp/solene-profile"])),
            Some(PathBuf::from("/tmp/solene-profile"))
        );
        assert_eq!(
            profile_dir_from_args(args(&["--profile-dir=/tmp/solene-profile", "--mock"])),
            Some(PathBuf::from("/tmp/solene-profile"))
        );
        assert_eq!(profile_dir_from_args(args(&["--profile-dir", ""])), None);
    }

    #[test]
    fn relative_profile_paths_become_absolute() {
        let path = absolute_profile_path(PathBuf::from("./prof"));
        assert!(path.is_absolute());
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("prof")
        );
        let absolute = absolute_profile_path(PathBuf::from("/tmp/prof"));
        assert_eq!(absolute, PathBuf::from("/tmp/prof"));
    }

    #[test]
    fn initial_url_argument_accepts_url_forms() {
        assert_eq!(
            initial_url_from_args(args(&["--url", "https://example.com/"])),
            Some("https://example.com/".to_string())
        );
        assert_eq!(
            initial_url_from_args(args(&["--mock", "--url=https://github.com/"])),
            Some("https://github.com/".to_string())
        );
        assert_eq!(
            initial_url_from_args(args(&["https://www.wikipedia.org/"])),
            Some("https://www.wikipedia.org/".to_string())
        );
        assert_eq!(initial_url_from_args(args(&["--mock", "not-a-url"])), None);
    }

    #[test]
    fn theme_argument_accepts_both_forms() {
        assert_eq!(
            theme_name_from_args(args(&["--mock", "--theme-name", "wavestorm"])),
            Some("wavestorm".to_string())
        );
        assert_eq!(
            theme_name_from_args(args(&["--theme-name=neutral", "--mock"])),
            Some("neutral".to_string())
        );
        assert_eq!(theme_name_from_args(args(&["--theme-name", "  "])), None);
        assert_eq!(theme_name_from_args(args(&["--mock"])), None);
    }
}
