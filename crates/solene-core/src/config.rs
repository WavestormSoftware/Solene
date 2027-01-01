use crate::settings::{Extra, SETTINGS, Value, is_typed};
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
                "downloads".to_string(),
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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    pub layout: LayoutConfig,
    pub toolbar: ToolbarConfig,
    pub appearance: AppearanceConfig,
    pub search: SearchConfig,
    pub keys: BTreeMap<String, String>,
    /// Settings from `crate::settings` that differ from their default.
    pub extra: Extra,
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

/// Intermediate TOML value for a known section so invalid section types can
/// still report a line number while allowing other sections to apply.
#[derive(Debug)]
enum RawTableOrOther {
    Table(BTreeMap<String, toml::Spanned<toml::Value>>),
    Other(&'static str),
}

impl<'de> Deserialize<'de> for RawTableOrOther {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct SectionVisitor;

        impl<'de> serde::de::Visitor<'de> for SectionVisitor {
            type Value = RawTableOrOther;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a TOML table")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut entries = BTreeMap::new();
                while let Some((key, value)) =
                    map.next_entry::<String, toml::Spanned<toml::Value>>()?
                {
                    entries.insert(key, value);
                }
                Ok(RawTableOrOther::Table(entries))
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(RawTableOrOther::Other("boolean"))
            }

            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(RawTableOrOther::Other("integer"))
            }

            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(RawTableOrOther::Other("integer"))
            }

            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(RawTableOrOther::Other("float"))
            }

            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(RawTableOrOther::Other("string"))
            }

            fn visit_string<E>(self, _: String) -> Result<Self::Value, E> {
                Ok(RawTableOrOther::Other("string"))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
                Ok(RawTableOrOther::Other("array"))
            }
        }

        deserializer.deserialize_any(SectionVisitor)
    }
}

/// Intermediate TOML shape with unknown sections and unknown keys ignored so
/// user comments, unknown sections, and future keys are preserved.
#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    layout: Option<toml::Spanned<RawTableOrOther>>,
    toolbar: Option<toml::Spanned<RawTableOrOther>>,
    appearance: Option<toml::Spanned<RawTableOrOther>>,
    search: Option<toml::Spanned<RawTableOrOther>>,
    keys: Option<toml::Spanned<RawTableOrOther>>,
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

fn record_error(first_error: &mut Option<ConfigError>, error: ConfigError) {
    if first_error.is_none() {
        *first_error = Some(error);
    }
}

fn value_type_name(value: &toml::Value) -> &'static str {
    match value {
        toml::Value::String(_) => "string",
        toml::Value::Integer(_) => "integer",
        toml::Value::Float(_) => "float",
        toml::Value::Boolean(_) => "boolean",
        toml::Value::Datetime(_) => "datetime",
        toml::Value::Array(_) => "array",
        toml::Value::Table(_) => "table",
    }
}

fn section_table<'a>(
    section: &str,
    raw: Option<&'a toml::Spanned<RawTableOrOther>>,
    source: &str,
    first_error: &mut Option<ConfigError>,
) -> Result<Option<&'a BTreeMap<String, toml::Spanned<toml::Value>>>, ()> {
    let Some(spanned) = raw else {
        return Ok(None);
    };
    match spanned.get_ref() {
        RawTableOrOther::Table(table) => Ok(Some(table)),
        RawTableOrOther::Other(kind) => {
            record_error(
                first_error,
                ConfigError::new(
                    Some(line_number(source, spanned.span().start)),
                    format!("invalid type for [{section}]: expected table, got {kind}"),
                ),
            );
            Err(())
        }
    }
}

fn parse_enum_from_value<T: Copy>(
    field: &str,
    entry: Option<&toml::Spanned<toml::Value>>,
    source: &str,
    default: T,
    fallback: T,
    options: &[(&str, T)],
    first_error: &mut Option<ConfigError>,
) -> T {
    let Some(entry) = entry else {
        return default;
    };
    let line = Some(line_number(source, entry.span().start));
    let Some(text) = entry.get_ref().as_str() else {
        record_error(
            first_error,
            ConfigError::new(
                line,
                format!(
                    "invalid type for {field}: expected string, got {}",
                    value_type_name(entry.get_ref())
                ),
            ),
        );
        return fallback;
    };
    for (name, parsed) in options {
        if text == *name {
            return *parsed;
        }
    }
    let expected = options
        .iter()
        .map(|(name, _)| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ");
    record_error(
        first_error,
        ConfigError::new(
            line,
            format!("invalid {field} value `{text}`; expected one of: {expected}"),
        ),
    );
    fallback
}

fn parse_sidebar_width_from_value(
    entry: Option<&toml::Spanned<toml::Value>>,
    source: &str,
    default: u16,
    fallback: u16,
    first_error: &mut Option<ConfigError>,
) -> u16 {
    let Some(entry) = entry else {
        return default;
    };
    let line = Some(line_number(source, entry.span().start));
    let Some(width) = entry.get_ref().as_integer() else {
        record_error(
            first_error,
            ConfigError::new(
                line,
                format!(
                    "invalid type for layout.sidebar_width: expected integer, got {}",
                    value_type_name(entry.get_ref())
                ),
            ),
        );
        return fallback;
    };
    if !(i64::from(SIDEBAR_WIDTH_MIN)..=i64::from(SIDEBAR_WIDTH_MAX)).contains(&width) {
        record_error(
            first_error,
            ConfigError::new(
                line,
                format!(
                    "layout.sidebar_width must be between {SIDEBAR_WIDTH_MIN} and {SIDEBAR_WIDTH_MAX}, got {width}"
                ),
            ),
        );
        return fallback;
    }
    width as u16
}

fn parse_bool_from_value(
    field: &str,
    entry: Option<&toml::Spanned<toml::Value>>,
    source: &str,
    default: bool,
    fallback: bool,
    first_error: &mut Option<ConfigError>,
) -> bool {
    let Some(entry) = entry else {
        return default;
    };
    match entry.get_ref().as_bool() {
        Some(value) => value,
        None => {
            record_error(
                first_error,
                ConfigError::new(
                    Some(line_number(source, entry.span().start)),
                    format!(
                        "invalid type for {field}: expected boolean, got {}",
                        value_type_name(entry.get_ref())
                    ),
                ),
            );
            fallback
        }
    }
}

fn parse_string_from_value(
    field: &str,
    entry: Option<&toml::Spanned<toml::Value>>,
    source: &str,
    default: String,
    fallback: &str,
    first_error: &mut Option<ConfigError>,
) -> String {
    let Some(entry) = entry else {
        return default;
    };
    match entry.get_ref().as_str() {
        Some(value) => value.to_string(),
        None => {
            record_error(
                first_error,
                ConfigError::new(
                    Some(line_number(source, entry.span().start)),
                    format!(
                        "invalid type for {field}: expected string, got {}",
                        value_type_name(entry.get_ref())
                    ),
                ),
            );
            fallback.to_string()
        }
    }
}

fn parse_string_list_from_value(
    field: &str,
    entry: Option<&toml::Spanned<toml::Value>>,
    source: &str,
    default: Vec<String>,
    fallback: &[String],
    first_error: &mut Option<ConfigError>,
) -> Vec<String> {
    let Some(entry) = entry else {
        return default;
    };
    let line = Some(line_number(source, entry.span().start));
    let Some(items) = entry.get_ref().as_array() else {
        record_error(
            first_error,
            ConfigError::new(
                line,
                format!(
                    "invalid type for {field}: expected array of strings, got {}",
                    value_type_name(entry.get_ref())
                ),
            ),
        );
        return fallback.to_vec();
    };
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let Some(text) = item.as_str() else {
            record_error(
                first_error,
                ConfigError::new(
                    line,
                    format!(
                        "invalid type for {field}: expected array of strings, got {}",
                        value_type_name(item)
                    ),
                ),
            );
            return fallback.to_vec();
        };
        parsed.push(text.to_string());
    }
    parsed
}

/// All color fields a custom theme file may set in `[colors]` (ThemeTokens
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
    "raised",
    "scrim",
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
    /// How see-through the window shell is, 0 (solid) to 100. Wins over the
    /// setting.
    pub transparency: Option<f32>,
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
    transparency: Option<toml::Spanned<toml::Value>>,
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
/// fields, invalid colors, out-of-range spacing or unknown base names are
/// rejected with the 1-based line number.
pub fn parse_theme_file(source: &str) -> Result<ThemeFileConfig, ConfigError> {
    let raw: RawThemeFile =
        toml::from_str(source).map_err(|error| config_error_from_toml(source, &error))?;
    let base = match raw.base {
        Some(base) => {
            let value = base.get_ref().as_str();
            if !matches!(value, "neutral" | "dark") {
                return Err(ConfigError::new(
                    Some(line_number(source, base.span().start)),
                    format!("invalid theme base `{value}`; expected one of: `neutral`, `dark`"),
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
    let transparency = match raw.transparency {
        Some(raw) => match theme_number(&raw).filter(|value| (0.0..=100.0).contains(value)) {
            Some(value) => Some(value as f32),
            None => {
                return Err(ConfigError::new(
                    Some(line_number(source, raw.span().start)),
                    "theme transparency must be a number between 0 and 100",
                ));
            }
        },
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
        transparency,
        colors,
        radii,
        font_sans,
        font_mono,
    })
}

/// Parses a Solene configuration file leniently: unknown sections and unknown
/// keys are ignored, omitted known keys use `Config::default()`, and any single
/// invalid value records a line-numbered `ConfigError` while keeping only that
/// field's `fallback` value so all other valid settings still apply.
pub fn parse_config_lenient(source: &str, fallback: &Config) -> (Config, Option<ConfigError>) {
    let raw: RawConfig = match toml::from_str(source) {
        Ok(raw) => raw,
        Err(error) => {
            return (
                fallback.clone(),
                Some(config_error_from_toml(source, &error)),
            );
        }
    };
    let defaults = Config::default();
    let mut first_error = None;

    let layout = match section_table("layout", raw.layout.as_ref(), source, &mut first_error) {
        Ok(Some(table)) => LayoutConfig {
            tabs: parse_enum_from_value(
                "layout.tabs",
                table.get("tabs"),
                source,
                defaults.layout.tabs,
                fallback.layout.tabs,
                &[
                    ("vertical", TabsLayout::Vertical),
                    ("horizontal", TabsLayout::Horizontal),
                ],
                &mut first_error,
            ),
            sidebar_side: parse_enum_from_value(
                "layout.sidebar_side",
                table.get("sidebar_side"),
                source,
                defaults.layout.sidebar_side,
                fallback.layout.sidebar_side,
                &[("left", SidebarSide::Left), ("right", SidebarSide::Right)],
                &mut first_error,
            ),
            sidebar_width: parse_sidebar_width_from_value(
                table.get("sidebar_width"),
                source,
                defaults.layout.sidebar_width,
                fallback.layout.sidebar_width,
                &mut first_error,
            ),
            collapsed: parse_bool_from_value(
                "layout.collapsed",
                table.get("collapsed"),
                source,
                defaults.layout.collapsed,
                fallback.layout.collapsed,
                &mut first_error,
            ),
            frameless: parse_bool_from_value(
                "layout.frameless",
                table.get("frameless"),
                source,
                defaults.layout.frameless,
                fallback.layout.frameless,
                &mut first_error,
            ),
            page_card: parse_bool_from_value(
                "layout.page_card",
                table.get("page_card"),
                source,
                defaults.layout.page_card,
                fallback.layout.page_card,
                &mut first_error,
            ),
        },
        Ok(None) => defaults.layout,
        Err(()) => fallback.layout.clone(),
    };

    let toolbar = match section_table("toolbar", raw.toolbar.as_ref(), source, &mut first_error) {
        Ok(Some(table)) => ToolbarConfig {
            left: parse_string_list_from_value(
                "toolbar.left",
                table.get("left"),
                source,
                defaults.toolbar.left,
                &fallback.toolbar.left,
                &mut first_error,
            ),
            right: parse_string_list_from_value(
                "toolbar.right",
                table.get("right"),
                source,
                defaults.toolbar.right,
                &fallback.toolbar.right,
                &mut first_error,
            ),
            address_bar: parse_enum_from_value(
                "toolbar.address_bar",
                table.get("address_bar"),
                source,
                defaults.toolbar.address_bar,
                fallback.toolbar.address_bar,
                &[
                    ("centered", AddressBarLayout::Centered),
                    ("fill", AddressBarLayout::Fill),
                ],
                &mut first_error,
            ),
            address_shows: parse_enum_from_value(
                "toolbar.address_shows",
                table.get("address_shows"),
                source,
                defaults.toolbar.address_shows,
                fallback.toolbar.address_shows,
                &[("host", AddressShows::Host), ("full", AddressShows::Full)],
                &mut first_error,
            ),
        },
        Ok(None) => defaults.toolbar,
        Err(()) => fallback.toolbar.clone(),
    };

    let appearance = match section_table(
        "appearance",
        raw.appearance.as_ref(),
        source,
        &mut first_error,
    ) {
        Ok(Some(table)) => AppearanceConfig {
            mode: parse_enum_from_value(
                "appearance.mode",
                table.get("mode"),
                source,
                defaults.appearance.mode,
                fallback.appearance.mode,
                &[
                    ("system", AppearanceMode::System),
                    ("light", AppearanceMode::Light),
                    ("dark", AppearanceMode::Dark),
                ],
                &mut first_error,
            ),
            theme: parse_string_from_value(
                "appearance.theme",
                table.get("theme"),
                source,
                defaults.appearance.theme,
                &fallback.appearance.theme,
                &mut first_error,
            ),
            density: parse_enum_from_value(
                "appearance.density",
                table.get("density"),
                source,
                defaults.appearance.density,
                fallback.appearance.density,
                &[
                    ("compact", Density::Compact),
                    ("normal", Density::Normal),
                    ("roomy", Density::Roomy),
                ],
                &mut first_error,
            ),
            accent: parse_string_from_value(
                "appearance.accent",
                table.get("accent"),
                source,
                defaults.appearance.accent,
                &fallback.appearance.accent,
                &mut first_error,
            ),
        },
        Ok(None) => defaults.appearance,
        Err(()) => fallback.appearance.clone(),
    };

    let search = match section_table("search", raw.search.as_ref(), source, &mut first_error) {
        Ok(Some(table)) => SearchConfig {
            default: parse_string_from_value(
                "search.default",
                table.get("default"),
                source,
                defaults.search.default,
                &fallback.search.default,
                &mut first_error,
            ),
            bangs: parse_bool_from_value(
                "search.bangs",
                table.get("bangs"),
                source,
                defaults.search.bangs,
                fallback.search.bangs,
                &mut first_error,
            ),
            suggestions: parse_bool_from_value(
                "search.suggestions",
                table.get("suggestions"),
                source,
                defaults.search.suggestions,
                fallback.search.suggestions,
                &mut first_error,
            ),
        },
        Ok(None) => defaults.search,
        Err(()) => fallback.search.clone(),
    };

    let keys = match section_table("keys", raw.keys.as_ref(), source, &mut first_error) {
        Ok(Some(table)) => {
            let mut parsed = BTreeMap::new();
            for (chord, entry) in table {
                match entry.get_ref().as_str() {
                    Some(action) => {
                        parsed.insert(chord.clone(), action.to_string());
                    }
                    None => {
                        record_error(
                            &mut first_error,
                            ConfigError::new(
                                Some(line_number(source, entry.span().start)),
                                format!(
                                    "invalid type for keys.{chord}: expected string, got {}",
                                    value_type_name(entry.get_ref())
                                ),
                            ),
                        );
                        if let Some(prev) = fallback.keys.get(chord) {
                            parsed.insert(chord.clone(), prev.clone());
                        }
                    }
                }
            }
            parsed
        }
        Ok(None) => defaults.keys,
        Err(()) => fallback.keys.clone(),
    };

    let extra = parse_extra(source, fallback, &mut first_error);

    (
        Config {
            layout,
            toolbar,
            appearance,
            search,
            keys,
            extra,
        },
        first_error,
    )
}

/// What settings are called now, and the last part of their name in files that
/// are still around.
pub(crate) const RENAMED: [(&str, &str); 1] = [("start.favorites", "favourites")];

fn old_key(key: &str) -> Option<&'static str> {
    RENAMED
        .iter()
        .find(|(now, _)| *now == key)
        .map(|(_, old)| *old)
}

/// What a choice is called now.
fn new_value(value: &str) -> &str {
    match value {
        "neighbour" => "neighbor",
        value => value,
    }
}

/// Settings described in `crate::settings` that have no typed field.
fn parse_extra(source: &str, fallback: &Config, first_error: &mut Option<ConfigError>) -> Extra {
    let mut extra = Extra::new();
    let Ok(tables) = toml::from_str::<BTreeMap<String, toml::Spanned<RawTableOrOther>>>(source)
    else {
        return extra;
    };
    for setting in SETTINGS.iter().filter(|s| !is_typed(s.key)) {
        let (table, key) = setting.key.split_once('.').expect("table.key");
        let Some(RawTableOrOther::Table(entries)) = tables.get(table).map(|t| t.get_ref()) else {
            continue;
        };
        let entry = entries
            .get(key)
            .or_else(|| entries.get(old_key(setting.key)?));
        let Some(entry) = entry else {
            continue;
        };
        let parsed = match entry.get_ref() {
            toml::Value::Boolean(value) => Ok(Value::Bool(*value)),
            toml::Value::Integer(value) => Ok(Value::Int(*value)),
            toml::Value::String(value) => Ok(Value::Text(new_value(value).into())),
            toml::Value::Array(items) => items
                .iter()
                .map(|item| item.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
                .map(Value::List)
                .ok_or_else(|| format!("invalid type for {}: expected strings", setting.key)),
            other => Err(format!(
                "invalid type for {}: got {}",
                setting.key,
                value_type_name(other)
            )),
        };
        match parsed.and_then(|value| setting.check(&value).map(|()| value)) {
            Ok(value) if value != setting.default() => {
                extra.insert(setting.key.to_string(), value);
            }
            Ok(_) => {}
            Err(message) => {
                let line = Some(line_number(source, entry.span().start));
                record_error(first_error, ConfigError::new(line, message));
                if let Some(previous) = fallback.extra.get(setting.key) {
                    extra.insert(setting.key.to_string(), previous.clone());
                }
            }
        }
    }
    extra
}

/// Parses a Solene configuration file, filling in defaults for omitted
/// sections and keys and ignoring unknown sections and keys.
pub fn parse_config(source: &str) -> Result<Config, ConfigError> {
    let (config, error) = parse_config_lenient(source, &Config::default());
    match error {
        Some(error) => Err(error),
        None => Ok(config),
    }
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

        let (config, error) = parse_config_lenient(&contents, &self.config);
        self.config = config;
        self.last_contents = Some(contents);
        match error {
            None => {
                self.last_error = None;
                ReloadResult::Reloaded
            }
            Some(error) => {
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
theme = "midnight"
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
        assert_eq!(
            config.toolbar.right,
            vec!["extensions", "downloads", "menu"]
        );
        assert_eq!(config.toolbar.address_bar, AddressBarLayout::Centered);
        assert_eq!(config.toolbar.address_shows, AddressShows::Host);
        assert_eq!(config.appearance.mode, AppearanceMode::System);
        assert_eq!(config.appearance.theme, "neutral");
        assert_eq!(config.appearance.density, Density::Normal);
        assert_eq!(config.appearance.accent, "sunset");
        assert_eq!(config.search.default, "duckduckgo");
        assert!(config.search.bangs);
        assert!(!config.search.suggestions);
        assert!(config.keys.is_empty());
        assert_eq!(crate::keys::chords_for(&config, "tab.new"), ["ctrl+t"]);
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
        assert_eq!(config.appearance.theme, "midnight");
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
    fn wrong_types_report_line_numbers_and_unknown_keys_are_ignored() {
        let error = parse_config("[layout]\ncollapsed = \"yes\"\n").unwrap_err();
        assert_eq!(error.line, Some(2));
        assert!(error.message.contains("invalid type"), "{error}");

        // Unknown keys in known sections and unknown top-level sections/keys are
        // kept rather than rejected so forward-compatible / user-annotated files load.
        let with_unknown = parse_config(
            "top_extra = 42\n[layout]\ntabs = \"horizontal\"\nbogus = 1\n[surprise]\nfoo = 1\n",
        )
        .expect("unknown keys and sections should be accepted");
        assert_eq!(with_unknown.layout.tabs, TabsLayout::Horizontal);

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
    fn a_setting_is_still_found_under_its_old_name() {
        let on = |source: &str| parse_config(source).unwrap().on("start.favorites");
        assert!(!on("[start]\nfavourites = false\n"));
        assert!(on("[start]\nfavourites = false\nfavorites = true\n"));

        // Turning it back on is not undone by the old line.
        let config = parse_config("[tabs]\nclose_selects = \"neighbour\"\n").unwrap();
        assert_eq!(config.text("tabs.close_selects"), "neighbor");
        let old = "[start]\nfavourites = false\n";
        let mut config = parse_config(old).unwrap();
        config.extra.remove("start.favorites");
        assert!(on(&crate::settings_edit::update_config_text(old, &config)));
    }

    #[test]
    fn one_bad_value_does_not_block_other_valid_settings() {
        let dir = TempDir::new("partial-valid");
        let path = dir.file("solene.toml");
        std::fs::write(
            &path,
            "# keep comment\n[layout]\nsidebar_width = 240\nfuture_flag = true\n[appearance]\nmode = \"dark\"\n[future_section]\nalpha = 1\n",
        )
        .unwrap();
        let mut store = ConfigStore::new(&path);
        assert!(store.last_error().is_none());
        assert_eq!(store.config().layout.sidebar_width, 240);
        assert_eq!(store.config().appearance.mode, AppearanceMode::Dark);

        // Now break only layout.sidebar_width while changing appearance.mode and search.default.
        std::fs::write(
            &path,
            "# keep comment\n[layout]\nsidebar_width = 999\ncollapsed = true\nfuture_flag = true\n[appearance]\nmode = \"light\"\n[search]\ndefault = \"kagi\"\n[future_section]\nalpha = 1\n",
        )
        .unwrap();
        match store.reload() {
            ReloadResult::Failed(error) => {
                assert_eq!(error.line, Some(3));
                assert!(error.message.contains("sidebar_width"), "{error}");
            }
            other => panic!("expected Failed with partial apply, got {other:?}"),
        }
        // Only the invalid field keeps its last-good value; every valid field applies!
        assert_eq!(store.config().layout.sidebar_width, 240);
        assert!(store.config().layout.collapsed);
        assert_eq!(store.config().appearance.mode, AppearanceMode::Light);
        assert_eq!(store.config().search.default, "kagi");
    }

    #[test]
    fn save_config_accepts_and_preserves_unknown_keys_and_sections() {
        let dir = TempDir::new("preserve-unknown");
        let path = dir.file("solene.toml");
        let original = "# Header comment\n[layout]\nsidebar_width = 210 # inline\ncustom_key = \"keep\"\n\n[experimental]\nenabled = true\n";
        std::fs::write(&path, original).unwrap();
        let mut store = ConfigStore::new(&path);
        assert!(store.last_error().is_none());
        let mut updated = store.config().clone();
        updated.layout.sidebar_width = 260;
        store
            .save_config(&updated)
            .expect("save should succeed with unknown keys and sections");
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("# Header comment"), "{saved}");
        assert!(saved.contains("sidebar_width = 260 # inline"), "{saved}");
        assert!(saved.contains("custom_key = \"keep\""), "{saved}");
        assert!(saved.contains("[experimental]\nenabled = true"), "{saved}");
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
