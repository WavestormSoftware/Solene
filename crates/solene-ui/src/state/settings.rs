//! Settings page state: live edits to `solene.toml`, theme folder cache and
//! the shortcut chord editor.

use super::*;
use solene_core::Density;
use solene_core::actions::{ACTIONS, action_label, default_chords};
use std::collections::BTreeMap;

pub(crate) const BUILTIN_THEMES: &[(&str, &str)] =
    &[("neutral", "Neutral"), ("wavestorm", "Wavestorm")];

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

pub(crate) const TOOLBAR_ITEMS: &[(&str, &str)] = &[
    ("sidebar", "Sidebar"),
    ("back", "Back"),
    ("forward", "Forward"),
    ("reload", "Reload"),
    ("extensions", "Extensions"),
    ("profile", "Profile"),
    ("menu", "Menu"),
];

pub(crate) fn toolbar_item_label(name: &str) -> String {
    TOOLBAR_ITEMS
        .iter()
        .find(|(id, _)| *id == name)
        .map(|(_, label)| (*label).to_string())
        .unwrap_or_else(|| name.to_string())
}

pub(crate) fn search_engine_label(name: &str) -> String {
    SEARCH_ENGINES
        .iter()
        .find(|(id, _)| id.eq_ignore_ascii_case(name))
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShortcutConflict {
    pub(crate) action: String,
    pub(crate) chord: String,
    pub(crate) other_action: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayoutPreset {
    Classic,
    Wide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolbarSide {
    Left,
    Right,
}

#[derive(Default)]
pub(crate) struct SettingsUi {
    pub(crate) status: Option<String>,
    pub(crate) error: Option<String>,
    /// Custom theme names (file stems) found in the themes folder.
    pub(crate) themes: Vec<String>,
    /// Cache of the selected custom theme file.
    pub(crate) custom_theme: Option<CachedCustomTheme>,
    pub(crate) shortcut_input: TextEdit,
    pub(crate) shortcut_target: Option<String>,
    pub(crate) shortcut_conflict: Option<ShortcutConflict>,
    pub(crate) shortcut_error: Option<String>,
}

pub(crate) fn is_config_controlled_action(action: &str) -> bool {
    matches!(action, "tab.new" | "address.focus" | "sidebar.toggle")
}

pub(crate) fn canonical_chord(chord: &str) -> String {
    validate_chord(chord).unwrap_or_else(|_| chord.trim().to_ascii_lowercase())
}

/// Validate and canonicalize a shortcut chord: optional `ctrl`/`alt`/`shift`
/// modifiers followed by a key. Returns the lowercase canonical form.
pub(crate) fn validate_chord(input: &str) -> Result<String, String> {
    let raw = input.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return Err("Shortcut chord cannot be empty.".to_string());
    }
    let (mod_text, key) = if raw == "+" {
        ("", "+")
    } else if raw.ends_with("++") {
        (&raw[..raw.len() - 2], "+")
    } else if let Some(index) = raw.rfind('+') {
        let key = &raw[index + 1..];
        if key.is_empty() {
            return Err("Shortcut chord is missing a key after `+`.".to_string());
        }
        (&raw[..index], key)
    } else {
        ("", raw.as_str())
    };
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    if !mod_text.is_empty() {
        for part in mod_text.split('+') {
            match part {
                "ctrl" => {
                    if ctrl {
                        return Err("Shortcut chord repeats the `ctrl` modifier.".to_string());
                    }
                    ctrl = true;
                }
                "alt" => {
                    if alt {
                        return Err("Shortcut chord repeats the `alt` modifier.".to_string());
                    }
                    alt = true;
                }
                "shift" => {
                    if shift {
                        return Err("Shortcut chord repeats the `shift` modifier.".to_string());
                    }
                    shift = true;
                }
                "" => return Err("Shortcut chord has an empty modifier.".to_string()),
                other => {
                    return Err(format!(
                        "Unknown modifier `{other}`; use ctrl, alt or shift."
                    ));
                }
            }
        }
    }
    if matches!(key, "ctrl" | "alt" | "shift") {
        return Err("Shortcut chord is missing a key after the modifier.".to_string());
    }
    let key_valid = if key.chars().count() == 1 {
        key.chars().next().is_some_and(|ch| ch.is_ascii_graphic())
    } else if let Some(rest) = key.strip_prefix('f') {
        !rest.starts_with('0')
            && rest
                .parse::<u8>()
                .is_ok_and(|number| (1..=24).contains(&number))
    } else {
        matches!(
            key,
            "tab"
                | "enter"
                | "escape"
                | "backspace"
                | "delete"
                | "insert"
                | "home"
                | "end"
                | "pageup"
                | "pagedown"
                | "left"
                | "right"
                | "up"
                | "down"
                | "space"
        )
    };
    if !key_valid {
        return Err(format!(
            "Unknown key `{key}`. Use a letter, number, F1–F24 or a named key such as Tab, Enter, Escape or Left."
        ));
    }
    let mut canonical = String::new();
    if ctrl {
        canonical.push_str("ctrl+");
    }
    if alt {
        canonical.push_str("alt+");
    }
    if shift {
        canonical.push_str("shift+");
    }
    canonical.push_str(key);
    Ok(canonical)
}

/// Every chord mapped to its effective action, mirroring `action_for_key`:
/// explicit `[keys]` entries win, then default chords for actions not
/// controlled by the `[keys]` table.
pub(crate) fn effective_binding_map(config: &Config) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for (chord, action) in &config.keys {
        map.insert(canonical_chord(chord), action.clone());
    }
    for spec in ACTIONS {
        if is_config_controlled_action(spec.id) {
            continue;
        }
        for chord in spec.default_chords {
            let canonical = canonical_chord(chord);
            map.entry(canonical).or_insert_with(|| spec.id.to_string());
        }
    }
    map
}

pub(crate) fn effective_bindings(config: &Config, action: &str) -> Vec<String> {
    effective_binding_map(config)
        .into_iter()
        .filter(|(_, owner)| owner == action)
        .map(|(chord, _)| chord)
        .collect()
}

pub(crate) fn toolbar_available_items(config: &Config) -> Vec<&'static str> {
    TOOLBAR_ITEMS
        .iter()
        .filter(|(id, _)| {
            !config.toolbar.left.iter().any(|item| item == id)
                && !config.toolbar.right.iter().any(|item| item == id)
        })
        .map(|(id, _)| *id)
        .collect()
}

fn normalized_sidebar_width(width: i32) -> u16 {
    let clamped = width.clamp(SIDEBAR_MIN as i32, SIDEBAR_MAX as i32);
    let snapped = if (clamped as f32 - SIDEBAR_DEFAULT).abs() <= 8.0 {
        SIDEBAR_DEFAULT as i32
    } else {
        clamped
    };
    snapped as u16
}

impl State {
    pub(crate) fn open_settings_page(&mut self) {
        self.settings.status = None;
        self.settings.error = None;
        self.settings.shortcut_error = None;
        self.settings.shortcut_conflict = None;
        let _ = self.refresh_theme_cache_inner(false);
        let _ = self.refresh_custom_themes();
        self.navigate_active("solene://settings");
    }

    /// Re-read the themes folder listing and the selected custom theme file.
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

    /// Refresh the selected theme file cache/error (used on config reloads).
    pub(crate) fn refresh_theme(&mut self) -> bool {
        self.refresh_theme_cache_inner(false)
    }

    fn commit_config(&mut self, next: Config) -> bool {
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
                    self.last_address_sig = None;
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

    fn update_settings(&mut self, change: impl FnOnce(&mut Config)) -> bool {
        let mut next = self.config.clone();
        change(&mut next);
        if next == self.config {
            return false;
        }
        self.commit_config(next)
    }

    pub(crate) fn set_appearance_mode(&mut self, mode: AppearanceMode) -> bool {
        self.update_settings(|config| config.appearance.mode = mode)
    }

    pub(crate) fn set_theme_choice(&mut self, theme: &str) -> bool {
        let theme = theme.trim();
        if theme.is_empty() {
            self.settings.error = Some("Theme name cannot be empty.".to_string());
            return false;
        }
        self.update_settings(|config| config.appearance.theme = theme.to_string())
    }

    pub(crate) fn set_density(&mut self, density: Density) -> bool {
        self.update_settings(|config| config.appearance.density = density)
    }

    pub(crate) fn set_accent(&mut self, accent: &str) -> bool {
        let accent = accent.trim();
        if accent.is_empty() {
            self.settings.error = Some("Accent name cannot be empty.".to_string());
            return false;
        }
        self.update_settings(|config| config.appearance.accent = accent.to_string())
    }

    pub(crate) fn set_tabs_layout(&mut self, tabs: solene_core::TabsLayout) -> bool {
        self.update_settings(|config| config.layout.tabs = tabs)
    }

    pub(crate) fn set_sidebar_side(&mut self, side: SidebarSide) -> bool {
        self.update_settings(|config| config.layout.sidebar_side = side)
    }

    pub(crate) fn set_sidebar_width(&mut self, width: i32) -> bool {
        let width = normalized_sidebar_width(width);
        self.update_settings(|config| config.layout.sidebar_width = width)
    }

    pub(crate) fn adjust_sidebar_width(&mut self, delta: i32) -> bool {
        let next = normalized_sidebar_width(self.config.layout.sidebar_width as i32 + delta);
        self.update_settings(|config| config.layout.sidebar_width = next)
    }

    pub(crate) fn set_collapsed(&mut self, collapsed: bool) -> bool {
        self.update_settings(|config| config.layout.collapsed = collapsed)
    }

    pub(crate) fn set_frameless(&mut self, frameless: bool) -> bool {
        self.update_settings(|config| config.layout.frameless = frameless)
    }

    pub(crate) fn set_page_card(&mut self, page_card: bool) -> bool {
        self.update_settings(|config| config.layout.page_card = page_card)
    }

    pub(crate) fn apply_layout_preset(&mut self, preset: LayoutPreset) -> bool {
        let mut next = self.config.clone();
        match preset {
            LayoutPreset::Classic => {
                next.layout = solene_core::LayoutConfig::default();
                next.toolbar = solene_core::ToolbarConfig::default();
                next.appearance = solene_core::AppearanceConfig::default();
            }
            LayoutPreset::Wide => {
                next.layout = solene_core::LayoutConfig {
                    tabs: solene_core::TabsLayout::Horizontal,
                    sidebar_side: SidebarSide::Right,
                    sidebar_width: 320,
                    collapsed: false,
                    frameless: false,
                    page_card: true,
                };
                next.toolbar = solene_core::ToolbarConfig::default();
                next.toolbar.address_bar = solene_core::AddressBarLayout::Fill;
                next.appearance = solene_core::AppearanceConfig {
                    theme: "wavestorm".to_string(),
                    ..solene_core::AppearanceConfig::default()
                };
            }
        }
        if next == self.config {
            return false;
        }
        self.commit_config(next)
    }

    pub(crate) fn toolbar_add(&mut self, side: ToolbarSide, item: &str) -> bool {
        if !TOOLBAR_ITEMS.iter().any(|(id, _)| *id == item) {
            self.settings.error = Some(format!("Unknown toolbar button `{item}`."));
            self.settings.status = None;
            return false;
        }
        if self.config.toolbar.left.iter().any(|name| name == item)
            || self.config.toolbar.right.iter().any(|name| name == item)
        {
            self.settings.error = Some(format!(
                "Toolbar already contains {}.",
                toolbar_item_label(item)
            ));
            self.settings.status = None;
            return false;
        }
        self.update_settings(|config| match side {
            ToolbarSide::Left => config.toolbar.left.push(item.to_string()),
            ToolbarSide::Right => config.toolbar.right.push(item.to_string()),
        })
    }

    pub(crate) fn toolbar_move(&mut self, side: ToolbarSide, index: usize, delta: isize) -> bool {
        let list = match side {
            ToolbarSide::Left => &self.config.toolbar.left,
            ToolbarSide::Right => &self.config.toolbar.right,
        };
        let len = list.len();
        if index >= len {
            return false;
        }
        let target = index as isize + delta;
        if target < 0 || target >= len as isize {
            return false;
        }
        let target = target as usize;
        self.update_settings(|config| {
            let list = match side {
                ToolbarSide::Left => &mut config.toolbar.left,
                ToolbarSide::Right => &mut config.toolbar.right,
            };
            let item = list.remove(index);
            list.insert(target, item);
        })
    }

    pub(crate) fn toolbar_remove(&mut self, side: ToolbarSide, index: usize) -> bool {
        let list = match side {
            ToolbarSide::Left => &self.config.toolbar.left,
            ToolbarSide::Right => &self.config.toolbar.right,
        };
        if index >= list.len() {
            return false;
        }
        self.update_settings(|config| {
            let list = match side {
                ToolbarSide::Left => &mut config.toolbar.left,
                ToolbarSide::Right => &mut config.toolbar.right,
            };
            list.remove(index);
        })
    }

    pub(crate) fn set_address_bar_layout(&mut self, layout: solene_core::AddressBarLayout) -> bool {
        self.update_settings(|config| config.toolbar.address_bar = layout)
    }

    pub(crate) fn set_address_shows(&mut self, shows: AddressShows) -> bool {
        self.update_settings(|config| config.toolbar.address_shows = shows)
    }

    pub(crate) fn set_search_engine_choice(&mut self, engine: &str) -> bool {
        if !SEARCH_ENGINES
            .iter()
            .any(|(id, _)| id.eq_ignore_ascii_case(engine))
        {
            self.settings.error = Some(format!("Unknown search engine `{engine}`."));
            self.settings.status = None;
            return false;
        }
        let engine = engine.to_ascii_lowercase();
        self.update_settings(|config| config.search.default = engine)
    }

    pub(crate) fn set_search_bangs(&mut self, bangs: bool) -> bool {
        self.update_settings(|config| config.search.bangs = bangs)
    }

    pub(crate) fn set_search_suggestions(&mut self, suggestions: bool) -> bool {
        self.update_settings(|config| config.search.suggestions = suggestions)
    }

    pub(crate) fn select_shortcut_action(&mut self, action: &str) {
        self.settings.shortcut_target = Some(action.to_string());
        self.settings.shortcut_conflict = None;
        self.settings.shortcut_error = None;
        let chord = effective_bindings(&self.config, action)
            .into_iter()
            .next()
            .unwrap_or_default();
        self.settings.shortcut_input.text = chord;
        let len = self.settings.shortcut_input.text.len();
        self.settings.shortcut_input.set_selection(0, len);
    }

    pub(crate) fn clear_shortcut_feedback(&mut self) {
        self.settings.shortcut_conflict = None;
        self.settings.shortcut_error = None;
    }

    pub(crate) fn assign_shortcut(&mut self) -> bool {
        let Some(action) = self.settings.shortcut_target.clone() else {
            self.settings.shortcut_error =
                Some("Choose an action to edit before assigning a shortcut.".to_string());
            return false;
        };
        let raw = self.settings.shortcut_input.text.clone();
        let chord = match validate_chord(&raw) {
            Ok(chord) => chord,
            Err(message) => {
                self.settings.shortcut_conflict = None;
                self.settings.shortcut_error = Some(message);
                return false;
            }
        };
        let map = effective_binding_map(&self.config);
        if let Some(owner) = map.get(&chord)
            && owner != &action
        {
            let other_label = action_label(owner);
            self.settings.shortcut_conflict = Some(ShortcutConflict {
                action: action.clone(),
                chord: chord.clone(),
                other_action: owner.to_string(),
            });
            self.settings.shortcut_error = Some(format!(
                "{} is already bound to {}. Choose Replace to reassign it or Cancel to keep the existing shortcut.",
                format_chord(&chord),
                other_label
            ));
            return false;
        }
        if map.get(&chord).is_some_and(|owner| owner == &action) {
            self.settings.shortcut_conflict = None;
            self.settings.shortcut_error = None;
            self.settings.status = Some(format!(
                "{} is already bound to {}.",
                format_chord(&chord),
                action_label(&action)
            ));
            return false;
        }
        let mut next = self.config.clone();
        let stale: Vec<String> = next
            .keys
            .keys()
            .filter(|key| canonical_chord(key) == chord && key.as_str() != chord.as_str())
            .cloned()
            .collect();
        for key in stale {
            next.keys.remove(&key);
        }
        next.keys.insert(chord.clone(), action.clone());
        let saved = self.commit_config(next);
        if saved {
            self.settings.shortcut_conflict = None;
            self.settings.shortcut_error = None;
            self.settings.status = Some(format!(
                "{} assigned to {}.",
                format_chord(&chord),
                action_label(&action)
            ));
        }
        saved
    }

    pub(crate) fn replace_shortcut_conflict(&mut self) -> bool {
        let Some(conflict) = self.settings.shortcut_conflict.clone() else {
            return false;
        };
        let mut next = self.config.clone();
        let stale: Vec<String> = next
            .keys
            .keys()
            .filter(|key| canonical_chord(key) == conflict.chord)
            .cloned()
            .collect();
        for key in stale {
            next.keys.remove(&key);
        }
        next.keys
            .insert(conflict.chord.clone(), conflict.action.clone());
        let saved = self.commit_config(next);
        if saved {
            self.settings.shortcut_conflict = None;
            self.settings.shortcut_error = None;
            self.settings.status = Some(format!(
                "{} reassigned to {}.",
                format_chord(&conflict.chord),
                action_label(&conflict.action)
            ));
        }
        saved
    }

    pub(crate) fn cancel_shortcut_conflict(&mut self) {
        self.settings.shortcut_conflict = None;
        self.settings.shortcut_error = None;
        self.settings.status = Some("Kept the existing shortcut.".to_string());
    }

    pub(crate) fn reset_shortcut(&mut self, action: &str) -> bool {
        let mut next = self.config.clone();
        next.keys.retain(|_, value| value != action);
        for chord in default_chords(action) {
            let canonical = canonical_chord(chord);
            let conflicting: Vec<String> = next
                .keys
                .keys()
                .filter(|key| canonical_chord(key) == canonical)
                .cloned()
                .collect();
            for key in conflicting {
                next.keys.remove(&key);
            }
            next.keys.insert(canonical, action.to_string());
        }
        let saved = if next == self.config {
            true
        } else {
            self.commit_config(next)
        };
        if saved {
            self.settings.shortcut_conflict = None;
            self.settings.shortcut_error = None;
            self.settings.status = Some(format!("{} reset to defaults.", action_label(action)));
            if self.settings.shortcut_target.as_deref() == Some(action) {
                self.select_shortcut_action(action);
            }
            return true;
        }
        false
    }

    pub(crate) fn reset_all_shortcuts(&mut self) -> bool {
        let mut next = self.config.clone();
        next.keys = Config::default().keys;
        let saved = if next == self.config {
            true
        } else {
            self.commit_config(next)
        };
        if saved {
            self.settings.shortcut_conflict = None;
            self.settings.shortcut_error = None;
            self.settings.status = Some("All shortcuts reset to defaults.".to_string());
            if let Some(target) = self.settings.shortcut_target.clone() {
                self.select_shortcut_action(&target);
            }
            return true;
        }
        false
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

    fn state_with(dir: &TempDir, contents: &str) -> State {
        let path = dir.path.join("solene.toml");
        std::fs::write(&path, contents).unwrap();
        State::new(Box::new(NullEngine), ConfigStore::new(path))
    }

    #[test]
    fn chord_validation_accepts_and_normalizes_valid_chords() {
        assert_eq!(validate_chord("Ctrl+T").unwrap(), "ctrl+t");
        assert_eq!(validate_chord("shift+ctrl+t").unwrap(), "ctrl+shift+t");
        assert_eq!(validate_chord("ctrl++").unwrap(), "ctrl++");
        assert_eq!(validate_chord("ctrl+shift++").unwrap(), "ctrl+shift++");
        assert_eq!(validate_chord("f11").unwrap(), "f11");
        assert_eq!(validate_chord("ctrl+,").unwrap(), "ctrl+,");
        assert_eq!(validate_chord("alt+left").unwrap(), "alt+left");
        assert_eq!(validate_chord("ctrl+tab").unwrap(), "ctrl+tab");
        for bad in [
            "",
            "ctrl+",
            "ctrl+shift",
            "ctrl+shift+shift+t",
            "hyper+t",
            "ctrl+ab",
            "ctrl+f25",
            "ctrl+f0",
            "ctrl+unknownkey",
            "cmd+t",
        ] {
            assert!(
                validate_chord(bad).is_err(),
                "expected `{bad}` to be invalid"
            );
        }
    }

    #[test]
    fn shortcuts_effective_bindings_include_config_and_defaults() {
        let config = Config::default();
        assert_eq!(effective_bindings(&config, "tab.new"), vec!["ctrl+t"]);
        assert_eq!(
            effective_bindings(&config, "tab.close"),
            vec!["ctrl+w"],
            "actions outside the default [keys] table use action defaults"
        );
        assert_eq!(
            effective_bindings(&config, "page.reload"),
            vec!["ctrl+r", "f5"]
        );
        let mut changed = config.clone();
        changed.keys.remove("ctrl+t");
        assert!(effective_bindings(&changed, "tab.new").is_empty());
        changed
            .keys
            .insert("alt+t".to_string(), "tab.new".to_string());
        assert_eq!(effective_bindings(&changed, "tab.new"), vec!["alt+t"]);
    }

    #[test]
    fn selecting_shortcut_action_prefills_current_chord() {
        let dir = TempDir::new("select");
        let mut state = state_with(&dir, "");
        state.select_shortcut_action("tab.new");
        assert_eq!(state.settings.shortcut_target.as_deref(), Some("tab.new"));
        assert_eq!(state.settings.shortcut_input.text, "ctrl+t");
        state.select_shortcut_action("tab.close");
        assert_eq!(state.settings.shortcut_input.text, "ctrl+w");
    }

    #[test]
    fn invalid_chord_does_not_change_config() {
        let dir = TempDir::new("invalid-chord");
        let mut state = state_with(&dir, "# keep\n");
        let before = state.config.clone();
        state.select_shortcut_action("tab.new");
        state.settings.shortcut_input.text = "ctrl+shift".to_string();
        assert!(!state.assign_shortcut());
        assert_eq!(state.config, before);
        assert!(state.settings.shortcut_error.is_some());
        assert!(state.settings.shortcut_conflict.is_none());
        assert!(state.settings.error.is_none());
    }

    #[test]
    fn conflict_requires_replace_or_cancel_and_names_other_action() {
        let dir = TempDir::new("conflict");
        let mut state = state_with(&dir, "# comment\n");
        let before = state.config.clone();
        state.select_shortcut_action("tab.new");
        state.settings.shortcut_input.text = "ctrl+w".to_string();
        assert!(!state.assign_shortcut());
        assert_eq!(state.config, before, "conflict must not change config");
        let error = state
            .settings
            .shortcut_error
            .clone()
            .expect("conflict message");
        assert!(error.contains("Close tab"), "{error}");
        assert!(error.contains("Ctrl+W"), "{error}");
        let conflict = state
            .settings
            .shortcut_conflict
            .clone()
            .expect("pending conflict");
        assert_eq!(conflict.action, "tab.new");
        assert_eq!(conflict.chord, "ctrl+w");
        assert_eq!(conflict.other_action, "tab.close");
        // Cancel leaves config untouched and clears pending state.
        state.cancel_shortcut_conflict();
        assert!(state.settings.shortcut_conflict.is_none());
        assert_eq!(state.config, before);
        // Assign again, then Replace overwrites the other binding.
        state.settings.shortcut_input.text = "ctrl+w".to_string();
        assert!(!state.assign_shortcut());
        assert!(state.replace_shortcut_conflict());
        assert_eq!(
            state.config.keys.get("ctrl+w").map(String::as_str),
            Some("tab.new")
        );
        assert!(effective_bindings(&state.config, "tab.close").is_empty());
        assert!(state.settings.shortcut_conflict.is_none());
        // Persisted and survives reload.
        let reloaded = ConfigStore::new(dir.path.join("solene.toml"));
        assert_eq!(reloaded.config(), &state.config);
        let text = std::fs::read_to_string(dir.path.join("solene.toml")).unwrap();
        assert!(text.contains("# comment"));
    }

    #[test]
    fn conflict_with_controlled_default_requires_replace_too() {
        let dir = TempDir::new("conflict-controlled");
        let mut state = state_with(&dir, "");
        state.select_shortcut_action("tab.close");
        state.settings.shortcut_input.text = "ctrl+t".to_string();
        assert!(!state.assign_shortcut());
        assert!(state.settings.shortcut_conflict.is_some());
        assert_eq!(
            state.config.keys.get("ctrl+t").map(String::as_str),
            Some("tab.new")
        );
        assert!(state.replace_shortcut_conflict());
        assert_eq!(
            state.config.keys.get("ctrl+t").map(String::as_str),
            Some("tab.close")
        );
        assert!(effective_bindings(&state.config, "tab.new").is_empty());
    }

    #[test]
    fn reset_shortcut_and_reset_all_restore_defaults() {
        let dir = TempDir::new("reset-shortcuts");
        let mut state = state_with(&dir, "");
        state.select_shortcut_action("tab.new");
        state.settings.shortcut_input.text = "alt+n".to_string();
        assert!(state.assign_shortcut());
        assert_eq!(
            state.config.keys.get("alt+n").map(String::as_str),
            Some("tab.new")
        );
        assert!(state.reset_shortcut("tab.new"));
        assert_eq!(effective_bindings(&state.config, "tab.new"), vec!["ctrl+t"]);
        // Remove a default binding for tab.close, then reset it.
        state.config.keys.remove("ctrl+t");
        state
            .config
            .keys
            .insert("ctrl+t".to_string(), "tab.close".to_string());
        state.reset_shortcut("tab.close");
        assert_eq!(
            effective_bindings(&state.config, "tab.close"),
            vec!["ctrl+w"]
        );
        // Reset all restores the 3-entry default table.
        state.config.keys.clear();
        state
            .config
            .keys
            .insert("alt+z".to_string(), "tab.new".to_string());
        assert!(state.reset_all_shortcuts());
        assert_eq!(state.config.keys, Config::default().keys);
    }

    #[test]
    fn invalid_existing_config_prevents_save_and_keeps_inline_error() {
        let dir = TempDir::new("bad-save");
        let path = dir.path.join("solene.toml");
        std::fs::write(&path, "# bad\n[layout]\nsidebar_width = 10 # why\n").unwrap();
        let mut state = State::new(Box::new(NullEngine), ConfigStore::new(&path));
        assert!(state.settings.error.is_none());
        assert!(!state.set_density(Density::Compact));
        assert_eq!(state.config.layout.sidebar_width, 200);
        let error = state.settings.error.clone().expect("inline error");
        assert!(error.contains("line 3"), "{error}");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# bad\n[layout]\nsidebar_width = 10 # why\n"
        );
    }

    #[test]
    fn presets_persist_and_reload() {
        let dir = TempDir::new("presets");
        let mut state = state_with(&dir, "# keep me\n");
        assert!(state.apply_layout_preset(LayoutPreset::Wide));
        assert_eq!(
            state.config.layout.tabs,
            solene_core::TabsLayout::Horizontal
        );
        assert_eq!(state.config.layout.sidebar_side, SidebarSide::Right);
        assert_eq!(state.config.layout.sidebar_width, 320);
        assert_eq!(
            state.config.toolbar.address_bar,
            solene_core::AddressBarLayout::Fill
        );
        assert_eq!(state.config.appearance.theme, "wavestorm");
        let reloaded = ConfigStore::new(dir.path.join("solene.toml"));
        assert_eq!(reloaded.config(), &state.config);
        assert!(
            std::fs::read_to_string(dir.path.join("solene.toml"))
                .unwrap()
                .contains("# keep me")
        );
        assert!(state.apply_layout_preset(LayoutPreset::Classic));
        assert_eq!(state.config.layout, solene_core::LayoutConfig::default());
        assert_eq!(
            state.config.appearance,
            solene_core::AppearanceConfig::default()
        );
        let reloaded = ConfigStore::new(dir.path.join("solene.toml"));
        assert_eq!(reloaded.config(), &state.config);
    }

    #[test]
    fn toolbar_add_move_remove_rejects_duplicates() {
        let dir = TempDir::new("toolbar");
        let mut state = state_with(&dir, "");
        assert_eq!(
            state.config.toolbar.left,
            vec!["sidebar", "back", "forward", "reload"]
        );
        assert!(!state.toolbar_add(ToolbarSide::Left, "menu"));
        assert!(state.settings.error.is_some());
        assert!(state.toolbar_remove(ToolbarSide::Left, 0));
        assert_eq!(state.config.toolbar.left, vec!["back", "forward", "reload"]);
        assert!(state.toolbar_add(ToolbarSide::Right, "sidebar"));
        assert_eq!(
            state.config.toolbar.right,
            vec!["extensions", "profile", "menu", "sidebar"]
        );
        assert!(state.toolbar_move(ToolbarSide::Right, 3, -1));
        assert_eq!(
            state.config.toolbar.right,
            vec!["extensions", "profile", "sidebar", "menu"]
        );
        assert!(!state.toolbar_move(ToolbarSide::Right, 0, -1));
        assert!(!state.toolbar_move(ToolbarSide::Right, 9, 1));
        assert!(!state.toolbar_add(ToolbarSide::Right, "sidebar"));
        assert_eq!(
            ConfigStore::new(dir.path.join("solene.toml")).config(),
            &state.config
        );
    }

    #[test]
    fn sidebar_width_clamps_and_snaps_to_200() {
        let dir = TempDir::new("width");
        let mut state = state_with(&dir, "");
        assert_eq!(state.config.layout.sidebar_width, 200);
        assert!(state.set_sidebar_width(220));
        assert_eq!(state.config.layout.sidebar_width, 220);
        assert!(state.set_sidebar_width(196));
        assert_eq!(state.config.layout.sidebar_width, 200);
        assert!(state.set_sidebar_width(100));
        assert_eq!(state.config.layout.sidebar_width, 160);
        assert!(state.set_sidebar_width(500));
        assert_eq!(state.config.layout.sidebar_width, 360);
        assert!(state.adjust_sidebar_width(-20));
        assert_eq!(state.config.layout.sidebar_width, 340);
        assert!(state.adjust_sidebar_width(-140));
        assert_eq!(state.config.layout.sidebar_width, 200);
    }
}
