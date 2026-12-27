//! Solene browser binary: wires the mock engine (phase 1) into the Rune UI.

#![forbid(unsafe_code)]

use std::path::PathBuf;

use solene_core::{ConfigStore, default_config_path};
use solene_engine::mock::MockEngine;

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

fn main() {
    // `--mock` is accepted and is the only engine wired in phase 1. Rune owns its own
    // tooling flags (`--snap`, `--tree`, `--scene`, ...); app arguments stay in extra_args().
    let engine = Box::new(MockEngine::new());
    let store = ConfigStore::new(config_path());
    let options = solene_ui::RunOptions {
        theme: theme_name(),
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
