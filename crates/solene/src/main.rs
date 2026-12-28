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

fn private_requested_from_args(mut args: impl Iterator<Item = String>) -> bool {
    args.any(|arg| arg == "--private")
}

fn private_requested() -> bool {
    private_requested_from_args(std::env::args().skip(1))
}

fn private_profile_path_in(base: &std::path::Path, pid: u32, nanos: u128) -> PathBuf {
    base.join(format!("solene-private-{pid}-{nanos}"))
}

fn create_private_directory(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut builder = std::fs::DirBuilder::new();
        builder.mode(0o700);
        builder.create(path)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
        Ok(())
    }
    #[cfg(not(unix))]
    {
        std::fs::create_dir(path)
    }
}

fn create_private_profile_dir() -> std::io::Result<PathBuf> {
    let base_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    for attempt in 0u128..16 {
        let path = private_profile_path_in(
            &std::env::temp_dir(),
            std::process::id(),
            base_nanos.wrapping_add(attempt),
        );
        match create_private_directory(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "could not create a unique private profile directory",
    ))
}

fn cleanup_private_profile_dir(path: &std::path::Path) {
    let _ = std::fs::remove_dir_all(path);
}

#[cfg(any(feature = "real", test))]
fn copy_tree_skipping_locks(
    source: &std::path::Path,
    dest: &std::path::Path,
) -> std::io::Result<()> {
    if !source.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if name_text.ends_with(".lock") {
            continue;
        }
        let from = entry.path();
        let to = dest.join(&name);
        if from.is_dir() {
            copy_tree_skipping_locks(&from, &to)?;
        } else if from.is_file() {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

#[cfg(any(feature = "real", test))]
fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

/// Ladybird binds an extension ID to the canonical package path stored in
/// ExtensionUUIDs.json. The private copy rewrites those source-profile paths to
/// its own ephemeral profile so packages load without touching the main profile.
#[cfg(any(feature = "real", test))]
fn rewrite_extension_uuid_paths(
    uuids_file: &std::path::Path,
    source_profile: &std::path::Path,
    private_profile: &std::path::Path,
) -> std::io::Result<()> {
    let Ok(text) = std::fs::read_to_string(uuids_file) else {
        return Ok(());
    };
    let source_root =
        std::fs::canonicalize(source_profile).unwrap_or_else(|_| source_profile.to_path_buf());
    let dest_root =
        std::fs::canonicalize(private_profile).unwrap_or_else(|_| private_profile.to_path_buf());
    let source_str = source_root.to_string_lossy().into_owned();
    let dest_str = dest_root.to_string_lossy().into_owned();
    let source_hex = hex_encode(source_str.as_bytes());
    let dest_hex = hex_encode(dest_str.as_bytes());
    let rewritten = text
        .replace(&source_str, &dest_str)
        .replace(&source_hex, &dest_hex);
    if rewritten != text {
        std::fs::write(uuids_file, rewritten)?;
    }
    Ok(())
}

#[cfg(any(feature = "real", test))]
fn copy_private_profile_extensions(
    source_profile: &std::path::Path,
    private_profile: &std::path::Path,
) -> std::io::Result<()> {
    let source_extensions = source_profile.join("data").join("Extensions");
    let dest_extensions = private_profile.join("data").join("Extensions");
    if source_extensions.is_dir() {
        copy_tree_skipping_locks(&source_extensions, &dest_extensions)?;
        rewrite_extension_uuid_paths(
            &dest_extensions.join("ExtensionUUIDs.json"),
            source_profile,
            private_profile,
        )?;
    }
    let settings = source_profile.join("config").join("Settings.json");
    if settings.is_file() {
        let dest = private_profile.join("config").join("Settings.json");
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(&settings, dest)?;
    }
    Ok(())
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

fn build_engine(
    use_mock: bool,
    profile_override: &Option<PathBuf>,
    private_profile: bool,
) -> Result<Box<dyn Engine>, String> {
    let _ = profile_override;
    let _ = private_profile;
    if !use_mock {
        #[cfg(feature = "real")]
        {
            let profile = profile_override.clone().unwrap_or_else(profile_dir);
            let options = RealEngineOptions {
                sdk_directory: None,
                profile_directory: Some(profile),
                mode: RealEngineMode::Normal,
                private_profile,
            };
            match RealEngine::with_options(options) {
                Ok(engine) => return Ok(Box::new(engine)),
                Err(error) => return Err(format!("failed to start the real engine: {error}")),
            }
        }
    }
    #[cfg(feature = "mock")]
    {
        Ok(Box::new(MockEngine::new()))
    }
    #[cfg(not(feature = "mock"))]
    {
        Err("this build has no mock engine; rebuild with --features mock".to_string())
    }
}

fn main() {
    // Rune owns its own tooling flags (`--snap`, `--tree`, `--scene`, ...);
    // app arguments stay in extra_args().
    let private_window = private_requested();
    let private_profile = if private_window {
        match create_private_profile_dir() {
            Ok(path) => Some(path),
            Err(error) => {
                eprintln!("solene: failed to create a temporary private profile: {error}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    #[cfg(feature = "real")]
    if let Some(path) = &private_profile {
        let source = profile_dir();
        if let Err(error) = copy_private_profile_extensions(&source, path) {
            eprintln!("solene: could not prepare extensions for the private window: {error}");
        }
    }
    let engine = match build_engine(mock_requested(), &private_profile, private_window) {
        Ok(engine) => engine,
        Err(error) => {
            if let Some(path) = &private_profile {
                cleanup_private_profile_dir(path);
            }
            eprintln!("solene: {error}");
            std::process::exit(1);
        }
    };
    let store = ConfigStore::new(config_path());
    let options = solene_ui::RunOptions {
        theme: theme_name(),
        initial_url: initial_url(),
        private_window,
    };
    solene_ui::run_with_options(engine, store, options);
    if let Some(path) = private_profile {
        cleanup_private_profile_dir(&path);
    }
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

    #[test]
    fn private_flag_is_recognized() {
        assert!(private_requested_from_args(args(&["--mock", "--private"])));
        assert!(!private_requested_from_args(args(&["--mock"])));
        assert!(!private_requested_from_args(args(&["--private-dir"])));
    }

    #[test]
    fn private_profile_dir_is_created_and_removed_with_contents() {
        let base = std::env::temp_dir().join(format!(
            "solene-private-profile-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&base).unwrap();
        let path = private_profile_path_in(&base, 4242, 99);
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("solene-private-4242-99")
        );
        std::fs::create_dir_all(path.join("data")).unwrap();
        std::fs::write(path.join("data/Ladybird.db"), b"test").unwrap();
        assert!(path.exists());
        cleanup_private_profile_dir(&path);
        assert!(!path.exists());
        assert!(base.exists());
        cleanup_private_profile_dir(&base);

        let created = create_private_profile_dir().expect("private profile dir");
        assert!(created.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&created).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "private profile dir must be 0700");
        }
        assert_eq!(
            created
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.starts_with("solene-private-")),
            Some(true)
        );
        std::fs::write(created.join("Cookies"), b"private").unwrap();
        cleanup_private_profile_dir(&created);
        assert!(!created.exists());
    }

    #[test]
    fn private_profile_copies_extensions_and_settings_without_locks() {
        let base = std::env::temp_dir().join(format!(
            "solene-private-ext-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let source = base.join("source");
        let dest = base.join("private");
        std::fs::create_dir_all(source.join("data/Extensions/Installed")).unwrap();
        std::fs::create_dir_all(source.join("data/Extensions/Storage")).unwrap();
        std::fs::create_dir_all(source.join("config")).unwrap();
        std::fs::write(
            source.join("data/Extensions/InstalledExtensions.json"),
            b"{}",
        )
        .unwrap();
        std::fs::write(source.join("data/Extensions/Installed/a.xpi"), b"xpi").unwrap();
        let source_root = std::fs::canonicalize(&source).unwrap();
        let source_str = source_root.to_string_lossy().into_owned();
        let source_hex = super::hex_encode(source_str.as_bytes());
        std::fs::write(
            source.join("data/Extensions/ExtensionUUIDs.json"),
            format!(
                r#"{{"id":{{"uuid":"u","directory":"{source_str}/data/Extensions/Installed/a.xpi","directoryBytes":"{}"}}}}"#,
                super::hex_encode(format!("{source_str}/data/Extensions/Installed/a.xpi").as_bytes())
            ),
        )
        .unwrap();
        std::fs::write(
            source.join("data/Extensions/InstalledExtensions.json.lock"),
            b"lock",
        )
        .unwrap();
        std::fs::write(source.join("config/Settings.json"), b"{}").unwrap();
        std::fs::create_dir_all(&dest).unwrap();

        copy_private_profile_extensions(&source, &dest).unwrap();

        assert_eq!(
            std::fs::read(dest.join("data/Extensions/Installed/a.xpi")).unwrap(),
            b"xpi"
        );
        assert_eq!(
            std::fs::read(dest.join("data/Extensions/InstalledExtensions.json")).unwrap(),
            b"{}"
        );
        assert_eq!(
            std::fs::read(dest.join("config/Settings.json")).unwrap(),
            b"{}"
        );
        assert!(
            !dest
                .join("data/Extensions/InstalledExtensions.json.lock")
                .exists()
        );
        let dest_root = std::fs::canonicalize(&dest).unwrap();
        let dest_str = dest_root.to_string_lossy();
        let uuids =
            std::fs::read_to_string(dest.join("data/Extensions/ExtensionUUIDs.json")).unwrap();
        assert!(uuids.contains(&format!("{dest_str}/data/Extensions/Installed/a.xpi")));
        assert!(!uuids.contains(&format!("{source_str}/data/Extensions/Installed/a.xpi")));
        assert!(!uuids.contains(&source_hex));
        assert!(
            !std::fs::symlink_metadata(dest.join("data/Extensions/Installed/a.xpi"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let _ = std::fs::remove_dir_all(base);
    }
}
