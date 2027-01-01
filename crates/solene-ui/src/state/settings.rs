//! Settings page state: live edits to `solene.toml`, theme folder cache and
//! the shortcut chord editor.

use super::*;

pub(crate) const BUILTIN_THEMES: &[(&str, &str)] = &[("neutral", "Neutral")];

pub(crate) const SEARCH_ENGINES: &[(&str, &str)] = &[
    ("duckduckgo", "DuckDuckGo"),
    ("google", "Google"),
    ("bing", "Bing"),
    ("brave", "Brave Search"),
    ("startpage", "Startpage"),
    ("kagi", "Kagi"),
    ("ecosia", "Ecosia"),
    ("mojeek", "Mojeek"),
    ("qwant", "Qwant"),
    ("yahoo", "Yahoo"),
    ("yandex", "Yandex"),
];

pub(crate) use crate::parts::toolbar::BUTTONS as TOOLBAR_ITEMS;

pub(crate) fn toolbar_item_label(name: &str) -> String {
    TOOLBAR_ITEMS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| name.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CustomThemeResult {
    Ok(solene_core::ThemeFileConfig),
    Err(String),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CachedCustomTheme {
    pub(crate) name: String,
    pub(crate) path: std::path::PathBuf,
    pub(crate) modified: Option<std::time::SystemTime>,
    pub(crate) result: CustomThemeResult,
    /// Last successfully parsed version of this theme file, kept so a later
    /// broken edit still renders the last good theme while showing the error.
    pub(crate) last_good: Option<solene_core::ThemeFileConfig>,
}

#[derive(Default)]
pub(crate) struct SettingsUi {
    pub(crate) status: Option<String>,
    pub(crate) error: Option<String>,
    /// Custom theme names (file stems) found in the themes folder.
    pub(crate) themes: Vec<String>,
    /// Cache of the selected custom theme file.
    pub(crate) custom_theme: Option<CachedCustomTheme>,
    /// The cached theme was changed here and is not in its file yet.
    pub(crate) theme_unsaved: bool,
}

pub(crate) fn toolbar_available_items(config: &Config) -> Vec<&'static str> {
    TOOLBAR_ITEMS
        .iter()
        .filter(|(id, _)| {
            !config.toolbar.left.iter().any(|item| item == id)
                && !config.toolbar.right.iter().any(|item| item == id)
                && crate::parts::toolbar::button_is_ready(id)
        })
        .map(|(id, _)| *id)
        .collect()
}

impl State {
    pub(crate) fn open_settings_page(&mut self) {
        self.settings.status = None;
        self.settings.error = None;
        let _ = self.refresh_theme_cache_inner(false);
        let _ = self.refresh_custom_themes();
        self.navigate_active("solene://settings");
    }

    /// Re-read the themes folder listing and the selected custom theme file.
    #[cfg(test)]
    pub(crate) fn refresh_themes_from_disk(&mut self) -> bool {
        let listed = self.refresh_custom_themes();
        let theme = self.refresh_theme_cache_inner(true);
        if self.theme_error.is_none() {
            self.settings.status = Some("Reloaded themes folder".to_string());
            self.settings.error = None;
        }
        let _ = (listed, theme);
        true
    }

    #[cfg(test)]
    pub(crate) fn reload_config_from_disk(&mut self) -> bool {
        let result = self.config_store.reload();
        let failed = match &result {
            ReloadResult::Failed(error) => Some(error.clone()),
            _ => None,
        };
        let changed = self.apply_config_reload(result);
        if let Some(error) = failed {
            self.settings.error = Some(error.to_string());
            self.settings.status = None;
        } else {
            self.settings.error = None;
            self.settings.status = Some("Reloaded solene.toml from disk".to_string());
        }
        let _ = self.refresh_custom_themes();
        let _ = changed;
        true
    }

    pub(crate) fn refresh_custom_themes(&mut self) -> bool {
        let dir = self.config_store.themes_dir();
        let mut names = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let is_toml = path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"));
                if !is_toml {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                if crate::theme::is_builtin_theme(stem)
                    || !crate::theme::valid_custom_theme_name(stem)
                {
                    continue;
                }
                names.push(stem.to_string());
            }
        }
        names.sort();
        names.dedup();
        let changed = names != self.settings.themes;
        self.settings.themes = names;
        changed
    }

    fn refresh_theme_cache_inner(&mut self, force: bool) -> bool {
        let theme_name = self.config.appearance.theme.trim().to_string();
        let held = self.settings.custom_theme.as_ref();
        if self.settings.theme_unsaved && held.is_some_and(|cache| cache.name == theme_name) {
            return false;
        }
        let previous_error = self.theme_error.clone();
        let previous_cache = self.settings.custom_theme.clone();

        if crate::theme::is_builtin_theme(&theme_name) {
            self.theme_error = None;
            return self.theme_error != previous_error;
        }

        let path = self
            .config_store
            .themes_dir()
            .join(format!("{theme_name}.toml"));
        let previous_last_good = previous_cache
            .as_ref()
            .filter(|cache| cache.name == theme_name)
            .and_then(|cache| cache.last_good.clone());

        if !crate::theme::valid_custom_theme_name(&theme_name) {
            let message = format!("invalid theme name `{theme_name}`");
            let cache = CachedCustomTheme {
                name: theme_name.clone(),
                path: std::path::PathBuf::new(),
                modified: None,
                result: CustomThemeResult::Err(message.clone()),
                last_good: previous_last_good,
            };
            self.settings.custom_theme = Some(cache);
            self.theme_error = Some(format!("Theme `{theme_name}`: {message}"));
            let changed =
                self.settings.custom_theme != previous_cache || self.theme_error != previous_error;
            return changed;
        }

        let metadata = std::fs::metadata(&path);
        let modified = metadata.as_ref().ok().and_then(|m| m.modified().ok());
        let missing = metadata
            .as_ref()
            .err()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound);
        // A theme that came with Solene once. Its name in an old settings file
        // is no mistake of the user.
        if missing && theme_name.eq_ignore_ascii_case("wavestorm") {
            self.settings.custom_theme = None;
            self.theme_error = None;
            return previous_cache.is_some() || previous_error.is_some();
        }
        let reusable = !force
            && metadata.is_ok()
            && previous_cache.as_ref().is_some_and(|cache| {
                cache.name == theme_name && cache.path == path && cache.modified == modified
            });

        if !reusable {
            const MAX_THEME_FILE_BYTES: u64 = 1024 * 1024;
            let result = if missing {
                Err("theme file not found".to_string())
            } else {
                match read_regular_file_limited(&path, MAX_THEME_FILE_BYTES) {
                    Ok(source) => {
                        solene_core::parse_theme_file(&source).map_err(|error| error.to_string())
                    }
                    Err(error) => Err(format!("cannot read theme file: {error}")),
                }
            };
            let (result, last_good) = match result {
                Ok(config) => {
                    let last_good = Some(config.clone());
                    (CustomThemeResult::Ok(config), last_good)
                }
                Err(message) => (CustomThemeResult::Err(message), previous_last_good),
            };
            self.settings.custom_theme = Some(CachedCustomTheme {
                name: theme_name.clone(),
                path: path.clone(),
                modified,
                result,
                last_good,
            });
        }

        if let Some(cache) = &self.settings.custom_theme {
            match &cache.result {
                CustomThemeResult::Ok(_) => self.theme_error = None,
                CustomThemeResult::Err(message) => {
                    self.theme_error = Some(format!("Theme {}: {}", path.display(), message));
                }
            }
        }
        self.settings.custom_theme != previous_cache || self.theme_error != previous_error
    }

    /// Show a changed theme at once. The file follows with [`Self::save_theme`].
    pub(crate) fn change_theme(&mut self, file: solene_core::ThemeFileConfig) {
        if let Some(cache) = &mut self.settings.custom_theme {
            cache.last_good = Some(file.clone());
            cache.result = CustomThemeResult::Ok(file);
            self.settings.theme_unsaved = true;
        }
    }

    /// Write a theme that was changed here. Comments in the file stay.
    pub(crate) fn save_theme(&mut self) {
        if !std::mem::take(&mut self.settings.theme_unsaved) {
            return;
        }
        let Some(cache) = &mut self.settings.custom_theme else {
            return;
        };
        let CustomThemeResult::Ok(file) = &cache.result else {
            return;
        };
        let old = std::fs::read_to_string(&cache.path).unwrap_or_default();
        let text = solene_core::update_theme_text(&old, file);
        match solene_core::write_atomic(&cache.path, text.as_bytes()) {
            Ok(()) => {
                let metadata = std::fs::metadata(&cache.path).ok();
                cache.modified = metadata.and_then(|file| file.modified().ok());
                self.settings.error = None;
            }
            Err(error) => {
                let path = cache.path.display();
                self.settings.error = Some(format!("Could not save {path}: {error}"));
            }
        }
    }

    /// Refresh the selected theme file cache/error (used on config reloads).
    pub(crate) fn refresh_theme(&mut self) -> bool {
        self.refresh_theme_cache_inner(false)
    }

    pub(crate) fn commit_config(&mut self, next: Config) -> bool {
        // Before another theme takes its place.
        self.save_theme();
        let previous = self.config.clone();
        match self.config_store.save_config(&next) {
            Ok(()) => {
                self.config = next;
                self.config_error = None;
                self.settings.error = None;
                self.settings.status =
                    Some(format!("Saved {}", self.config_store.path().display()));
                if previous.layout.frameless != self.config.layout.frameless {
                    self.frameless_revealed = !self.config.layout.frameless;
                    self.frameless_hide_at = None;
                }
                if previous.layout.sidebar_width != self.config.layout.sidebar_width {
                    self.sidebar_width_override = None;
                }
                if !self.address_focused && !self.suggestions_open {
                    self.refresh_address_if_idle();
                }
                let _ = self.sync_search_engine();
                let _ = self.refresh_theme_cache_inner(false);
                let _ = self.refresh_custom_themes();
                true
            }
            Err(error) => {
                self.settings.error = Some(format!(
                    "Could not save {}: {error}",
                    self.config_store.path().display()
                ));
                self.settings.status = None;
                false
            }
        }
    }

    pub(crate) fn update_settings(&mut self, change: impl FnOnce(&mut Config)) -> bool {
        let mut next = self.config.clone();
        change(&mut next);
        if next == self.config {
            return false;
        }
        self.commit_config(next)
    }

    pub(crate) fn set_theme_choice(&mut self, theme: &str) -> bool {
        let theme = theme.trim();
        if theme.is_empty() {
            self.settings.error = Some("Theme name cannot be empty.".to_string());
            return false;
        }
        self.update_settings(|config| config.appearance.theme = theme.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct NullEngine;

    impl Engine for NullEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }
        fn send(&self, _command: EngineCommand) -> Result<(), EngineError> {
            Ok(())
        }
        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }
        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}
        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "solene-settings-test-{}-{name}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn invalid_existing_config_prevents_save_and_keeps_inline_error() {
        let dir = TempDir::new("bad-save");
        let path = dir.path.join("solene.toml");
        std::fs::write(&path, "# bad\n[layout]\nsidebar_width = 10 # why\n").unwrap();
        let mut state = State::new(Box::new(NullEngine), ConfigStore::new(&path));
        assert!(state.settings.error.is_none());
        assert!(!state.update_settings(|config| config.appearance.density = solene_core::Density::Compact));
        assert_eq!(state.config.layout.sidebar_width, 200);
        let error = state.settings.error.clone().expect("inline error");
        assert!(error.contains("line 3"), "{error}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# bad\n[layout]\nsidebar_width = 10 # why\n"
        );
    }
}
