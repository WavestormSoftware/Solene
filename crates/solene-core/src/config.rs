use serde::Deserialize;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const SIDEBAR_WIDTH_MIN: u16 = 160;
const SIDEBAR_WIDTH_MAX: u16 = 360;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabsLayout {
    Vertical,
    Horizontal,
}

impl TabsLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarSide {
    Left,
    Right,
}

impl SidebarSide {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressBarLayout {
    Centered,
    Fill,
}

impl AddressBarLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Centered => "centered",
            Self::Fill => "fill",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressShows {
    Host,
    Full,
}

impl AddressShows {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Full => "full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceMode {
    System,
    Light,
    Dark,
}

impl AppearanceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Compact,
    Normal,
    Roomy,
}

impl Density {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Normal => "normal",
            Self::Roomy => "roomy",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutConfig {
    pub tabs: TabsLayout,
    pub sidebar_side: SidebarSide,
    pub sidebar_width: u16,
    pub collapsed: bool,
    pub frameless: bool,
    pub page_card: bool,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            tabs: TabsLayout::Vertical,
            sidebar_side: SidebarSide::Left,
            sidebar_width: 200,
            collapsed: false,
            frameless: false,
            page_card: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolbarConfig {
    pub left: Vec<String>,
    pub right: Vec<String>,
    pub address_bar: AddressBarLayout,
    pub address_shows: AddressShows,
}

impl Default for ToolbarConfig {
    fn default() -> Self {
        Self {
            left: vec![
                "sidebar".to_string(),
                "back".to_string(),
                "forward".to_string(),
                "reload".to_string(),
            ],
            right: vec![
                "extensions".to_string(),
                "profile".to_string(),
                "menu".to_string(),
            ],
            address_bar: AddressBarLayout::Centered,
            address_shows: AddressShows::Host,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceConfig {
    pub mode: AppearanceMode,
    pub theme: String,
    pub density: Density,
    pub accent: String,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            mode: AppearanceMode::System,
            theme: "neutral".to_string(),
            density: Density::Normal,
            accent: "sunset".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchConfig {
    pub default: String,
    pub bangs: bool,
    /// Remote search suggestions send the typed query to the search engine.
    /// Off unless the user turns them on.
    pub suggestions: bool,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            default: "duckduckgo".to_string(),
            bangs: true,
            suggestions: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub layout: LayoutConfig,
    pub toolbar: ToolbarConfig,
    pub appearance: AppearanceConfig,
    pub search: SearchConfig,
    pub keys: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        let mut keys = BTreeMap::new();
        keys.insert("ctrl+t".to_string(), "tab.new".to_string());
        keys.insert("ctrl+l".to_string(), "address.focus".to_string());
        keys.insert("ctrl+s".to_string(), "sidebar.toggle".to_string());
        Self {
            layout: LayoutConfig::default(),
            toolbar: ToolbarConfig::default(),
            appearance: AppearanceConfig::default(),
            search: SearchConfig::default(),
            keys,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub message: String,
}

impl ConfigError {
    pub fn new(line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            line,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {}: {}", line, self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReloadResult {
    Unchanged,
    Reloaded,
    Failed(ConfigError),
}

fn default_config_path_from(xdg_config_home: Option<&OsStr>, home: Option<&OsStr>) -> PathBuf {
    if let Some(dir) = xdg_config_home.filter(|value| !value.is_empty()) {
        PathBuf::from(dir).join("solene").join("solene.toml")
    } else if let Some(home) = home.filter(|value| !value.is_empty()) {
        PathBuf::from(home)
            .join(".config")
            .join("solene")
            .join("solene.toml")
    } else {
        PathBuf::from("solene.toml")
    }
}

pub fn default_config_path() -> PathBuf {
    let xdg = std::env::var_os("XDG_CONFIG_HOME");
    let home = std::env::var_os("HOME");
    default_config_path_from(xdg.as_deref(), home.as_deref())
}

fn absolute_profile_path(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .join(path)
    }
}

fn default_profile_dir_from(
    xdg_data_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> PathBuf {
    let path = if let Some(xdg) = xdg_data_home.filter(|value| !value.is_empty()) {
        PathBuf::from(xdg).join("solene").join("profile")
    } else if let Some(home) = home.filter(|value| !value.is_empty()) {
        PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("solene")
            .join("profile")
    } else {
        PathBuf::from("solene-profile")
    };
    absolute_profile_path(path)
}

/// Persistent LibWebView profile directory in Solene's own data folder
/// (`$XDG_DATA_HOME/solene/profile`, normally `~/.local/share/solene/profile`).
pub fn default_profile_dir() -> PathBuf {
    let xdg = std::env::var_os("XDG_DATA_HOME");
    let home = std::env::var_os("HOME");
    default_profile_dir_from(xdg.as_deref(), home.as_deref())
}

/// Intermediate TOML shape with every field optional so missing sections and
/// missing keys fall back to the defaults in `Config::default()`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    layout: Option<RawLayout>,
    toolbar: Option<RawToolbar>,
    appearance: Option<RawAppearance>,
    search: Option<RawSearch>,
    keys: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLayout {
    tabs: Option<toml::Spanned<String>>,
    sidebar_side: Option<toml::Spanned<String>>,
    sidebar_width: Option<toml::Spanned<i64>>,
    collapsed: Option<bool>,
    frameless: Option<bool>,
    page_card: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawToolbar {
    left: Option<Vec<String>>,
    right: Option<Vec<String>>,
    address_bar: Option<toml::Spanned<String>>,
    address_shows: Option<toml::Spanned<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAppearance {
    mode: Option<toml::Spanned<String>>,
    theme: Option<String>,
    density: Option<toml::Spanned<String>>,
    accent: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSearch {
    default: Option<String>,
    bangs: Option<bool>,
    suggestions: Option<bool>,
}

fn line_number(source: &str, byte_offset: usize) -> usize {
    let offset = byte_offset.min(source.len());
    source.as_bytes()[..offset]
        .iter()
        .filter(|&&byte| byte == b'\n')
        .count()
        + 1
}

fn config_error_from_toml(source: &str, error: &toml::de::Error) -> ConfigError {
    let line = error.span().map(|span| line_number(source, span.start));
    ConfigError::new(line, error.message().trim().to_string())
}

fn parse_enum_value<T: Copy>(
    field: &str,
    value: Option<&toml::Spanned<String>>,
    source: &str,
    default: T,
    options: &[(&str, T)],
) -> Result<T, ConfigError> {
    let Some(value) = value else {
        return Ok(default);
    };
    let text = value.get_ref().as_str();
    for (name, parsed) in options {
        if text == *name {
            return Ok(*parsed);
        }
    }
    let expected = options
        .iter()
        .map(|(name, _)| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    Err(ConfigError::new(
        Some(line_number(source, value.span().start)),
        format!("invalid {field} value `{text}`; expected one of: {expected}"),
    ))
}

fn parse_sidebar_width(
    value: Option<&toml::Spanned<i64>>,
    source: &str,
    default: u16,
) -> Result<u16, ConfigError> {
    let Some(value) = value else {
        return Ok(default);
    };
    let width = *value.get_ref();
    if !(i64::from(SIDEBAR_WIDTH_MIN)..=i64::from(SIDEBAR_WIDTH_MAX)).contains(&width) {
        return Err(ConfigError::new(
            Some(line_number(source, value.span().start)),
            format!(
                "layout.sidebar_width must be between {SIDEBAR_WIDTH_MIN} and {SIDEBAR_WIDTH_MAX}, got {width}"
            ),
        ));
    }
    Ok(width as u16)
}

/// All colour fields a custom theme file may set in `[colors]` (ThemeTokens
/// snake_case names).
pub const THEME_COLOR_FIELDS: &[&str] = &[
    "window_bg",
    "toolbar_bg",
    "sidebar_bg",
    "sidebar_border",
    "tab_hover_bg",
    "tab_active_bg",
    "tab_text",
    "tab_text_muted",
    "page_bg",
    "page_card_bg",
    "page_card_border",
    "text",
    "text_secondary",
    "text_muted",
    "address_bg",
    "address_border",
    "address_text",
    "address_placeholder",
    "control_hover",
    "control_pressed",
    "divider",
    "accent",
    "accent_text",
    "accent_soft",
    "gradient_start",
    "gradient_end",
    "danger",
    "grid_line",
];

/// All radius fields a custom theme file may set in `[radii]`.
pub const THEME_RADII_FIELDS: &[&str] = &[
    "radius_window",
    "radius_card",
    "radius_tab",
    "radius_address",
    "radius_button",
];

/// Parsed data-only custom theme file from `<config>/themes/<name>.toml`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThemeFileConfig {
    pub base: Option<String>,
    pub dark: Option<bool>,
    pub square: Option<bool>,
    pub uppercase_mono: Option<bool>,
    pub grid_lines: Option<bool>,
    pub spacing: Option<f32>,
    /// `[colors]` values are validated `#rrggbb` / `#rrggbbaa` strings.
    pub colors: BTreeMap<String, String>,
    /// `[radii]` corner radii in logical pixels.
    pub radii: BTreeMap<String, f32>,
    pub font_sans: Option<String>,
    pub font_mono: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawThemeFile {
    base: Option<toml::Spanned<String>>,
    dark: Option<bool>,
    square: Option<bool>,
    uppercase_mono: Option<bool>,
    grid_lines: Option<bool>,
    spacing: Option<toml::Spanned<toml::Value>>,
    colors: Option<BTreeMap<String, toml::Spanned<String>>>,
    radii: Option<BTreeMap<String, toml::Spanned<toml::Value>>>,
    fonts: Option<RawThemeFonts>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawThemeFonts {
    sans: Option<toml::Spanned<String>>,
    mono: Option<toml::Spanned<String>>,
}

fn theme_number(value: &toml::Spanned<toml::Value>) -> Option<f64> {
    match value.get_ref() {
        toml::Value::Float(number) => Some(*number),
        toml::Value::Integer(number) => Some(*number as f64),
        _ => None,
    }
}

fn validate_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    (hex.len() == 6 || hex.len() == 8) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Parses and validates a custom theme file. Only data is accepted: unknown
/// fields, invalid colours, out-of-range spacing or unknown base names are
/// rejected with the 1-based line number.
pub fn parse_theme_file(source: &str) -> Result<ThemeFileConfig, ConfigError> {
    let raw: RawThemeFile =
        toml::from_str(source).map_err(|error| config_error_from_toml(source, &error))?;
    let base = match raw.base {
        Some(base) => {
            let value = base.get_ref().as_str();
            if !matches!(value, "neutral" | "dark" | "wavestorm") {
                return Err(ConfigError::new(
                    Some(line_number(source, base.span().start)),
                    format!(
                        "invalid theme base `{value}`; expected one of: `neutral`, `dark`, `wavestorm`"
                    ),
                ));
            }
            Some(value.to_string())
        }
        None => None,
    };
    let spacing = match raw.spacing {
        Some(spacing) => {
            let line = Some(line_number(source, spacing.span().start));
            let Some(value) = theme_number(&spacing) else {
                return Err(ConfigError::new(
                    line,
                    "theme spacing must be a number between 0.8 and 1.4",
                ));
            };
            if !value.is_finite() || !(0.8..=1.4).contains(&value) {
                return Err(ConfigError::new(
                    line,
                    format!("theme spacing must be between 0.8 and 1.4, got {value}"),
                ));
            }
            Some(value as f32)
        }
        None => None,
    };
    let mut colors = BTreeMap::new();
    if let Some(raw_colors) = raw.colors {
        for (field, value) in raw_colors {
            let line = Some(line_number(source, value.span().start));
            if !THEME_COLOR_FIELDS.contains(&field.as_str()) {
                return Err(ConfigError::new(
                    line,
                    format!(
                        "unknown theme color field `colors.{field}`; expected one of: {}",
                        THEME_COLOR_FIELDS.join(", ")
                    ),
                ));
            }
            let hex = value.get_ref().as_str();
            if !validate_hex_color(hex) {
                return Err(ConfigError::new(
                    line,
                    format!(
                        "theme color `colors.{field}` must be #rrggbb or #rrggbbaa, got `{hex}`"
                    ),
                ));
            }
            colors.insert(field, hex.to_ascii_lowercase());
        }
    }
    let mut radii = BTreeMap::new();
    if let Some(raw_radii) = raw.radii {
        for (field, value) in raw_radii {
            let line = Some(line_number(source, value.span().start));
            if !THEME_RADII_FIELDS.contains(&field.as_str()) {
                return Err(ConfigError::new(
                    line,
                    format!(
                        "unknown theme radius field `radii.{field}`; expected one of: {}",
                        THEME_RADII_FIELDS.join(", ")
                    ),
                ));
            }
            let Some(radius) = theme_number(&value) else {
                return Err(ConfigError::new(
                    line,
                    format!("theme radius `radii.{field}` must be a number between 0 and 64"),
                ));
            };
            if !radius.is_finite() || !(0.0..=64.0).contains(&radius) {
                return Err(ConfigError::new(
                    line,
                    format!("theme radius `radii.{field}` must be between 0 and 64, got {radius}"),
                ));
            }
            radii.insert(field, radius as f32);
        }
    }
    let mut font_sans = None;
    let mut font_mono = None;
    if let Some(fonts) = raw.fonts {
        if let Some(sans) = fonts.sans {
            let value = sans.get_ref().trim().to_string();
            if value.is_empty() {
                return Err(ConfigError::new(
                    Some(line_number(source, sans.span().start)),
                    "theme font `fonts.sans` cannot be empty",
                ));
            }
            font_sans = Some(value);
        }
        if let Some(mono) = fonts.mono {
            let value = mono.get_ref().trim().to_string();
            if value.is_empty() {
                return Err(ConfigError::new(
                    Some(line_number(source, mono.span().start)),
                    "theme font `fonts.mono` cannot be empty",
                ));
            }
            font_mono = Some(value);
        }
    }
    Ok(ThemeFileConfig {
        base,
        dark: raw.dark,
        square: raw.square,
        uppercase_mono: raw.uppercase_mono,
        grid_lines: raw.grid_lines,
        spacing,
        colors,
        radii,
        font_sans,
        font_mono,
    })
}

/// Parses a Solene configuration file, filling in defaults for omitted
/// sections and keys.
pub fn parse_config(source: &str) -> Result<Config, ConfigError> {
    let raw: RawConfig =
        toml::from_str(source).map_err(|error| config_error_from_toml(source, &error))?;
    let defaults = Config::default();

    let raw_layout = raw.layout.unwrap_or_default();
    let layout = LayoutConfig {
        tabs: parse_enum_value(
            "layout.tabs",
            raw_layout.tabs.as_ref(),
            source,
            defaults.layout.tabs,
            &[
                ("vertical", TabsLayout::Vertical),
                ("horizontal", TabsLayout::Horizontal),
            ],
        )?,
        sidebar_side: parse_enum_value(
            "layout.sidebar_side",
            raw_layout.sidebar_side.as_ref(),
            source,
            defaults.layout.sidebar_side,
            &[("left", SidebarSide::Left), ("right", SidebarSide::Right)],
        )?,
        sidebar_width: parse_sidebar_width(
            raw_layout.sidebar_width.as_ref(),
            source,
            defaults.layout.sidebar_width,
        )?,
        collapsed: raw_layout.collapsed.unwrap_or(defaults.layout.collapsed),
        frameless: raw_layout.frameless.unwrap_or(defaults.layout.frameless),
        page_card: raw_layout.page_card.unwrap_or(defaults.layout.page_card),
    };

    let raw_toolbar = raw.toolbar.unwrap_or_default();
    let toolbar = ToolbarConfig {
        left: raw_toolbar.left.unwrap_or(defaults.toolbar.left),
        right: raw_toolbar.right.unwrap_or(defaults.toolbar.right),
        address_bar: parse_enum_value(
            "toolbar.address_bar",
            raw_toolbar.address_bar.as_ref(),
            source,
            defaults.toolbar.address_bar,
            &[
                ("centered", AddressBarLayout::Centered),
                ("fill", AddressBarLayout::Fill),
            ],
        )?,
        address_shows: parse_enum_value(
            "toolbar.address_shows",
            raw_toolbar.address_shows.as_ref(),
            source,
            defaults.toolbar.address_shows,
            &[("host", AddressShows::Host), ("full", AddressShows::Full)],
        )?,
    };

    let raw_appearance = raw.appearance.unwrap_or_default();
    let appearance = AppearanceConfig {
        mode: parse_enum_value(
            "appearance.mode",
            raw_appearance.mode.as_ref(),
            source,
            defaults.appearance.mode,
            &[
                ("system", AppearanceMode::System),
                ("light", AppearanceMode::Light),
                ("dark", AppearanceMode::Dark),
            ],
        )?,
        theme: raw_appearance.theme.unwrap_or(defaults.appearance.theme),
        density: parse_enum_value(
            "appearance.density",
            raw_appearance.density.as_ref(),
            source,
            defaults.appearance.density,
            &[
                ("compact", Density::Compact),
                ("normal", Density::Normal),
                ("roomy", Density::Roomy),
            ],
        )?,
        accent: raw_appearance.accent.unwrap_or(defaults.appearance.accent),
    };

    let raw_search = raw.search.unwrap_or_default();
    let search = SearchConfig {
        default: raw_search.default.unwrap_or(defaults.search.default),
        bangs: raw_search.bangs.unwrap_or(defaults.search.bangs),
        suggestions: raw_search
            .suggestions
            .unwrap_or(defaults.search.suggestions),
    };

    let keys = raw.keys.unwrap_or(defaults.keys);

    Ok(Config {
        layout,
        toolbar,
        appearance,
        search,
        keys,
    })
}

#[derive(Debug, Clone)]
pub struct ConfigStore {
    path: PathBuf,
    config: Config,
    last_error: Option<ConfigError>,
    last_modified: Option<SystemTime>,
    last_contents: Option<String>,
}

impl ConfigStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let mut store = Self {
            path,
            config: Config::default(),
            last_error: None,
            last_modified: None,
            last_contents: None,
        };
        let _ = store.reload();
        store
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn last_error(&self) -> Option<&ConfigError> {
        self.last_error.as_ref()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the config file and applies it. Keeps the last good config and
    /// records the error when parsing fails.
    pub fn reload(&mut self) -> ReloadResult {
        let contents = match std::fs::read_to_string(&self.path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let changed = self.last_contents.is_some()
                    || self.last_error.is_some()
                    || self.config != Config::default();
                self.config = Config::default();
                self.last_error = None;
                self.last_modified = None;
                self.last_contents = None;
                return if changed {
                    ReloadResult::Reloaded
                } else {
                    ReloadResult::Unchanged
                };
            }
            Err(error) => {
                let error = ConfigError::new(None, format!("cannot read config: {error}"));
                self.last_error = Some(error.clone());
                return ReloadResult::Failed(error);
            }
        };

        self.last_modified = std::fs::metadata(&self.path)
            .ok()
            .and_then(|metadata| metadata.modified().ok());

        if self.last_contents.as_deref() == Some(contents.as_str()) {
            return ReloadResult::Unchanged;
        }

        match parse_config(&contents) {
            Ok(config) => {
                self.config = config;
                self.last_contents = Some(contents);
                self.last_error = None;
                ReloadResult::Reloaded
            }
            Err(error) => {
                self.last_contents = Some(contents);
                self.last_error = Some(error.clone());
                ReloadResult::Failed(error)
            }
        }
    }

    /// Writes `config` to `solene.toml`, preserving comments, ordering and
    /// unknown lines in the existing file. Refuses to overwrite a file that
    /// does not currently parse and verifies the generated file round-trips to
    /// `config` before writing atomically. Updates the cached config/contents so
    /// the next `reload_if_changed` does not re-read the just-saved file.
    pub fn save_config(&mut self, config: &Config) -> Result<(), ConfigError> {
        let existing = match std::fs::read_to_string(&self.path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => {
                let error =
                    ConfigError::new(None, format!("cannot read config before save: {error}"));
                self.last_error = Some(error.clone());
                return Err(error);
            }
        };
        if let Err(error) = parse_config(&existing) {
            let error = ConfigError::new(
                error.line,
                format!(
                    "cannot save: existing solene.toml is invalid: {}",
                    error.message
                ),
            );
            self.last_error = Some(error.clone());
            return Err(error);
        }
        let updated = crate::settings_edit::update_config_text(&existing, config);
        match parse_config(&updated) {
            Ok(parsed) if parsed == *config => {}
            Ok(_) => {
                let error = ConfigError::new(
                    None,
                    "refusing to save: solene.toml cannot represent these settings without changing other values",
                );
                self.last_error = Some(error.clone());
                return Err(error);
            }
            Err(error) => {
                let error = ConfigError::new(
                    error.line,
                    format!("refusing to save invalid solene.toml: {}", error.message),
                );
                self.last_error = Some(error.clone());
                return Err(error);
            }
        }
        if let Err(error) = crate::storage::write_atomic(&self.path, updated.as_bytes()) {
            let error = ConfigError::new(None, format!("cannot write config: {error}"));
            self.last_error = Some(error.clone());
            return Err(error);
        }
        self.config = config.clone();
        self.last_contents = Some(updated);
        self.last_modified = std::fs::metadata(&self.path)
            .ok()
            .and_then(|metadata| metadata.modified().ok());
        self.last_error = None;
        Ok(())
    }

    /// Folder that contains `solene.toml` (empty for a bare relative filename).
    pub fn config_dir(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new(""))
    }

    /// User theme folder: `<config folder>/themes`.
    pub fn themes_dir(&self) -> PathBuf {
        self.config_dir().join("themes")
    }

    /// Reloads only when the file's modification time changed. A missing file
    /// resets to defaults instead of failing.
    pub fn reload_if_changed(&mut self) -> ReloadResult {
        let metadata = match std::fs::metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return self.reload();
            }
            Err(error) => {
                let error = ConfigError::new(None, format!("cannot stat config: {error}"));
                self.last_error = Some(error.clone());
                return ReloadResult::Failed(error);
            }
        };
        if let (Some(previous), Ok(modified)) = (self.last_modified, metadata.modified())
            && previous == modified
        {
            return ReloadResult::Unchanged;
        }
        self.reload()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "solene-core-config-{}-{name}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn file(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    const FULL_CONFIG: &str = r#"
# Solene configuration
[search]
default = "duckduckgo"
bangs = false

[appearance]
mode = "dark"
theme = "wavestorm"
density = "compact"
accent = "pink"

[toolbar]
left = ["sidebar", "reload"]
right = []
address_bar = "fill"
address_shows = "full"

[layout]
tabs = "horizontal"
sidebar_side = "right"
sidebar_width = 320
collapsed = true
frameless = true
page_card = false

[keys]
"ctrl+t" = "tab.new"
"ctrl+shift+p" = "palette.open"
"#;

    #[test]
    fn defaults_match_plan_schema() {
        let config = Config::default();
        assert_eq!(config.layout.tabs, TabsLayout::Vertical);
        assert_eq!(config.layout.sidebar_side, SidebarSide::Left);
        assert_eq!(config.layout.sidebar_width, 200);
        assert!(!config.layout.collapsed);
        assert!(!config.layout.frameless);
        assert!(config.layout.page_card);
        assert_eq!(
            config.toolbar.left,
            vec!["sidebar", "back", "forward", "reload"]
        );
        assert_eq!(config.toolbar.right, vec!["extensions", "profile", "menu"]);
        assert_eq!(config.toolbar.address_bar, AddressBarLayout::Centered);
        assert_eq!(config.toolbar.address_shows, AddressShows::Host);
        assert_eq!(config.appearance.mode, AppearanceMode::System);
        assert_eq!(config.appearance.theme, "neutral");
        assert_eq!(config.appearance.density, Density::Normal);
        assert_eq!(config.appearance.accent, "sunset");
        assert_eq!(config.search.default, "duckduckgo");
        assert!(config.search.bangs);
        assert!(!config.search.suggestions);
        assert_eq!(config.keys.len(), 3);
        assert_eq!(
            config.keys.get("ctrl+t").map(String::as_str),
            Some("tab.new")
        );
    }

    #[test]
    fn search_suggestions_are_off_unless_enabled() {
        assert!(!Config::default().search.suggestions);
        let config = parse_config("[search]\nsuggestions = true\n").unwrap();
        assert!(config.search.suggestions);
    }

    #[test]
    fn empty_and_comments_only_sources_use_defaults() {
        assert_eq!(parse_config("").unwrap(), Config::default());
        assert_eq!(
            parse_config("  \n# just a comment\n\n").unwrap(),
            Config::default()
        );
        assert_eq!(parse_config("\t\r\n").unwrap(), Config::default());
    }

    #[test]
    fn parses_full_config_in_any_order() {
        let config = parse_config(FULL_CONFIG).unwrap();
        assert_eq!(config.layout.tabs, TabsLayout::Horizontal);
        assert_eq!(config.layout.sidebar_side, SidebarSide::Right);
        assert_eq!(config.layout.sidebar_width, 320);
        assert!(config.layout.collapsed);
        assert!(config.layout.frameless);
        assert!(!config.layout.page_card);
        assert_eq!(config.toolbar.left, vec!["sidebar", "reload"]);
        assert!(config.toolbar.right.is_empty());
        assert_eq!(config.toolbar.address_bar, AddressBarLayout::Fill);
        assert_eq!(config.toolbar.address_shows, AddressShows::Full);
        assert_eq!(config.appearance.mode, AppearanceMode::Dark);
        assert_eq!(config.appearance.theme, "wavestorm");
        assert_eq!(config.appearance.density, Density::Compact);
        assert_eq!(config.appearance.accent, "pink");
        assert_eq!(config.search.default, "duckduckgo");
        assert!(!config.search.bangs);
        assert_eq!(config.keys.len(), 2);
        assert_eq!(
            config.keys.get("ctrl+t").map(String::as_str),
            Some("tab.new")
        );
        assert_eq!(
            config.keys.get("ctrl+shift+p").map(String::as_str),
            Some("palette.open")
        );
    }

    #[test]
    fn partial_sections_keep_defaults() {
        let config = parse_config("[layout]\ncollapsed = true\n").unwrap();
        assert!(config.layout.collapsed);
        assert_eq!(config.layout.sidebar_width, 200);
        assert_eq!(config.layout.tabs, TabsLayout::Vertical);
        assert_eq!(config.toolbar, ToolbarConfig::default());
        assert_eq!(config.appearance, AppearanceConfig::default());
        assert_eq!(config.search, SearchConfig::default());
        assert_eq!(config.keys, Config::default().keys);

        let config = parse_config("[keys]\n\"alt+x\" = \"close.tab\"\n").unwrap();
        assert_eq!(config.keys.len(), 1);
        assert_eq!(
            config.keys.get("alt+x").map(String::as_str),
            Some("close.tab")
        );
        assert_eq!(config.layout, LayoutConfig::default());

        let config = parse_config("[toolbar]\nleft = []\n").unwrap();
        assert!(config.toolbar.left.is_empty());
        assert_eq!(config.toolbar.right, ToolbarConfig::default().right);
    }

    #[test]
    fn all_enum_values_parse() {
        for (tabs, expected) in [
            ("vertical", TabsLayout::Vertical),
            ("horizontal", TabsLayout::Horizontal),
        ] {
            let config = parse_config(&format!("[layout]\ntabs = \"{tabs}\"\n")).unwrap();
            assert_eq!(config.layout.tabs, expected);
        }
        for (side, expected) in [("left", SidebarSide::Left), ("right", SidebarSide::Right)] {
            let config = parse_config(&format!("[layout]\nsidebar_side = \"{side}\"\n")).unwrap();
            assert_eq!(config.layout.sidebar_side, expected);
        }
        for (bar, expected) in [
            ("centered", AddressBarLayout::Centered),
            ("fill", AddressBarLayout::Fill),
        ] {
            let config = parse_config(&format!("[toolbar]\naddress_bar = \"{bar}\"\n")).unwrap();
            assert_eq!(config.toolbar.address_bar, expected);
        }
        for (shows, expected) in [("host", AddressShows::Host), ("full", AddressShows::Full)] {
            let config =
                parse_config(&format!("[toolbar]\naddress_shows = \"{shows}\"\n")).unwrap();
            assert_eq!(config.toolbar.address_shows, expected);
        }
        for (mode, expected) in [
            ("system", AppearanceMode::System),
            ("light", AppearanceMode::Light),
            ("dark", AppearanceMode::Dark),
        ] {
            let config = parse_config(&format!("[appearance]\nmode = \"{mode}\"\n")).unwrap();
            assert_eq!(config.appearance.mode, expected);
        }
        for (density, expected) in [
            ("compact", Density::Compact),
            ("normal", Density::Normal),
            ("roomy", Density::Roomy),
        ] {
            let config = parse_config(&format!("[appearance]\ndensity = \"{density}\"\n")).unwrap();
            assert_eq!(config.appearance.density, expected);
        }
    }

    #[test]
    fn bad_enum_reports_line_number() {
        let error = parse_config("[layout]\nsidebar_side = \"up\"\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("layout.sidebar_side"), "{error}");
        assert!(error.message.contains("`up`"), "{error}");

        let error = parse_config("# comment\n\n[appearance]\nmode = \"sepia\"\n").unwrap_err();
        assert_eq!(error.line, Some(4));
        assert!(error.message.contains("appearance.mode"), "{error}");

        let error = parse_config("[toolbar]\naddress_shows = \"path\"\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("toolbar.address_shows"), "{error}");
    }

    #[test]
    fn bad_sidebar_width_reports_line_number() {
        for width in [100, 159, 361, 1000] {
            let source = format!("[layout]\ntabs = \"vertical\"\nsidebar_width = {width}\n");
            let error = parse_config(&source).unwrap_err();
            assert_eq!(error.line, Some(3), "width {width}: {error}");
            assert!(error.message.contains("160"), "{error}");
            assert!(error.message.contains("360"), "{error}");
        }

        let error = parse_config("[layout]\nsidebar_width = \"wide\"\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("invalid type"), "{error}");

        let error = parse_config("[layout]\nsidebar_width = 200.5\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("invalid type"), "{error}");

        assert_eq!(
            parse_config("[layout]\nsidebar_width = 160\n")
                .unwrap()
                .layout
                .sidebar_width,
            160
        );
        assert_eq!(
            parse_config("[layout]\nsidebar_width = 360\n")
                .unwrap()
                .layout
                .sidebar_width,
            360
        );
    }

    #[test]
    fn wrong_types_and_unknown_keys_report_line_numbers() {
        let error = parse_config("[layout]\ncollapsed = \"yes\"\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("invalid type"), "{error}");

        let error = parse_config("[layout]\ntabs = \"vertical\"\nbogus = 1\n").unwrap_err();
        assert_eq!(error.line, Some(3));
        assert!(error.message.contains("bogus"), "{error}");

        let error = parse_config("[surprise]\nfoo = 1\n").unwrap_err();
        assert_eq!(error.line, Some(1));
        assert!(error.message.contains("surprise"), "{error}");

        let error = parse_config("[toolbar]\nleft = [\"sidebar\", 2]\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("invalid type"), "{error}");

        let error = parse_config("[keys]\n\"ctrl+t\" = 3\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("invalid type"), "{error}");

        let error = parse_config("[layout]\ntabs = [\n").unwrap_err();
        assert_eq!(error.line, Some(2));
    }

    #[test]
    fn config_store_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<ConfigStore>();
        assert_send::<Config>();
    }

    #[test]
    fn missing_file_loads_defaults() {
        let dir = TempDir::new("missing");
        let path = dir.file("does-not-exist/solene.toml");
        let mut store = ConfigStore::new(&path);
        assert_eq!(store.config(), &Config::default());
        assert!(store.last_error().is_none());
        assert_eq!(store.path(), path.as_path());
        assert_eq!(store.reload(), ReloadResult::Unchanged);
        assert_eq!(store.reload_if_changed(), ReloadResult::Unchanged);
        assert_eq!(store.config(), &Config::default());
    }

    #[test]
    fn empty_file_loads_defaults() {
        let dir = TempDir::new("empty");
        let path = dir.file("solene.toml");
        std::fs::write(&path, "").unwrap();
        let mut store = ConfigStore::new(&path);
        assert_eq!(store.config(), &Config::default());
        assert!(store.last_error().is_none());
        assert_eq!(store.reload(), ReloadResult::Unchanged);
        assert_eq!(store.reload_if_changed(), ReloadResult::Unchanged);
    }

    #[test]
    fn reload_loads_valid_and_keeps_last_good_on_error() {
        let dir = TempDir::new("reload");
        let path = dir.file("solene.toml");
        std::fs::write(
            &path,
            "[layout]\nsidebar_width = 240\n[appearance]\nmode = \"dark\"\n",
        )
        .unwrap();
        let mut store = ConfigStore::new(&path);
        assert!(store.last_error().is_none());
        assert_eq!(store.config().layout.sidebar_width, 240);
        assert_eq!(store.config().appearance.mode, AppearanceMode::Dark);

        assert_eq!(store.reload(), ReloadResult::Unchanged);
        assert_eq!(store.reload_if_changed(), ReloadResult::Unchanged);

        std::fs::write(&path, "[layout]\nsidebar_width = 280\n").unwrap();
        assert_eq!(store.reload(), ReloadResult::Reloaded);
        assert_eq!(store.config().layout.sidebar_width, 280);
        assert_eq!(store.config().appearance.mode, AppearanceMode::System);
        assert!(store.last_error().is_none());

        let bad = "[layout]\nsidebar_width = 999\n";
        std::fs::write(&path, bad).unwrap();
        match store.reload() {
            ReloadResult::Failed(error) => {
                assert_eq!(error.line, Some(2));
                assert!(error.message.contains("sidebar_width"), "{error}");
            }
            other => panic!("expected Failed, got {other:?}"),
        }
        assert_eq!(store.config().layout.sidebar_width, 280);
        assert!(store.last_error().is_some());
        assert_eq!(store.last_error().unwrap().line, Some(2));
        // The same invalid content is not parsed again, but the error stays.
        assert_eq!(store.reload(), ReloadResult::Unchanged);
        assert_eq!(store.config().layout.sidebar_width, 280);
        assert!(store.last_error().is_some());

        std::fs::write(&path, "[layout]\nsidebar_width = 300\n").unwrap();
        assert_eq!(store.reload(), ReloadResult::Reloaded);
        assert_eq!(store.config().layout.sidebar_width, 300);
        assert!(store.last_error().is_none());
    }

    #[test]
    fn new_with_invalid_file_reports_error_and_defaults() {
        let dir = TempDir::new("invalid-new");
        let path = dir.file("solene.toml");
        std::fs::write(&path, "[appearance]\nmode = \"neon\"\n").unwrap();
        let mut store = ConfigStore::new(&path);
        assert_eq!(store.config(), &Config::default());
        let error = store.last_error().expect("error recorded");
        assert_eq!(error.line, Some(2));

        std::fs::write(&path, "[appearance]\nmode = \"light\"\n").unwrap();
        assert_eq!(store.reload(), ReloadResult::Reloaded);
        assert!(store.last_error().is_none());
        assert_eq!(store.config().appearance.mode, AppearanceMode::Light);
    }

    #[test]
    fn reload_if_changed_tracks_file_writes_and_deletes() {
        let dir = TempDir::new("changed");
        let path = dir.file("solene.toml");
        std::fs::write(&path, "[layout]\nsidebar_width = 210\n").unwrap();
        let mut store = ConfigStore::new(&path);
        assert_eq!(store.config().layout.sidebar_width, 210);

        std::thread::sleep(Duration::from_millis(25));
        std::fs::write(&path, "[layout]\nsidebar_width = 230\n").unwrap();
        assert_eq!(store.reload_if_changed(), ReloadResult::Reloaded);
        assert_eq!(store.config().layout.sidebar_width, 230);

        assert_eq!(store.reload_if_changed(), ReloadResult::Unchanged);

        std::thread::sleep(Duration::from_millis(25));
        std::fs::write(&path, "[layout]\nsidebar_width = 12\n").unwrap();
        match store.reload_if_changed() {
            ReloadResult::Failed(error) => assert_eq!(error.line, Some(2)),
            other => panic!("expected Failed, got {other:?}"),
        }
        assert_eq!(store.config().layout.sidebar_width, 230);
        assert!(store.last_error().is_some());

        std::thread::sleep(Duration::from_millis(25));
        std::fs::write(&path, "[layout]\nsidebar_width = 250\n").unwrap();
        assert_eq!(store.reload_if_changed(), ReloadResult::Reloaded);
        assert_eq!(store.config().layout.sidebar_width, 250);
        assert!(store.last_error().is_none());

        std::fs::remove_file(&path).unwrap();
        assert_eq!(store.reload_if_changed(), ReloadResult::Reloaded);
        assert_eq!(store.config(), &Config::default());
        assert!(store.last_error().is_none());
        assert_eq!(store.reload_if_changed(), ReloadResult::Unchanged);
    }

    #[test]
    fn reload_if_changed_detects_new_file_at_missing_path() {
        let dir = TempDir::new("created-later");
        let path = dir.file("solene.toml");
        let mut store = ConfigStore::new(&path);
        assert_eq!(store.config(), &Config::default());
        std::fs::write(&path, "[search]\ndefault = \"kagi\"\n").unwrap();
        assert_eq!(store.reload_if_changed(), ReloadResult::Reloaded);
        assert_eq!(store.config().search.default, "kagi");
    }

    #[test]
    fn default_config_path_uses_xdg_then_home() {
        let xdg = OsStr::new("/tmp/xdg-config");
        let home = OsStr::new("/home/tester");
        assert_eq!(
            default_config_path_from(Some(xdg), Some(home)),
            PathBuf::from("/tmp/xdg-config/solene/solene.toml")
        );
        assert_eq!(
            default_config_path_from(Some(OsStr::new("")), Some(home)),
            PathBuf::from("/home/tester/.config/solene/solene.toml")
        );
        assert_eq!(
            default_config_path_from(None, Some(home)),
            PathBuf::from("/home/tester/.config/solene/solene.toml")
        );
        assert_eq!(
            default_config_path_from(Some(xdg), None),
            PathBuf::from("/tmp/xdg-config/solene/solene.toml")
        );
        assert_eq!(
            default_config_path_from(None, None),
            PathBuf::from("solene.toml")
        );
        assert_eq!(
            default_config_path_from(Some(OsStr::new("")), Some(OsStr::new(""))),
            PathBuf::from("solene.toml")
        );

        let actual = default_config_path();
        assert_eq!(actual.file_name(), Some(OsStr::new("solene.toml")));
    }

    #[test]
    fn default_profile_dir_is_absolute_even_for_fallbacks() {
        assert_eq!(
            default_profile_dir_from(Some(OsStr::new("/tmp/xdg-data")), None),
            PathBuf::from("/tmp/xdg-data/solene/profile")
        );
        assert_eq!(
            default_profile_dir_from(None, Some(OsStr::new("/home/tester"))),
            PathBuf::from("/home/tester/.local/share/solene/profile")
        );
        let fallback = default_profile_dir_from(None, None);
        assert!(fallback.is_absolute());
        assert_eq!(fallback.file_name(), Some(OsStr::new("solene-profile")));
        let relative = default_profile_dir_from(Some(OsStr::new("relative-data")), None);
        assert!(relative.is_absolute());
        assert!(relative.ends_with("relative-data/solene/profile"));
    }
}
