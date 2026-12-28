//! Built-in theme tokens for Solene, built-in accents and custom data-only theme
//! files from `<config>/themes/<name>.toml`.
//!
//! The gradient is reserved for exactly three places: the loading line, the
//! focus ring, and the selected item in Settings.

use std::path::Path;

use rune::Color;
use solene_core::{AppearanceMode, ThemeFileConfig, parse_theme_file};

/// Built-in accent choices: `(config id, display label)`. `sunset` is the
/// default used by the base `neutral_light`/`neutral_dark`/`wavestorm` tokens.
pub const ACCENTS: &[(&str, &str)] = &[
    ("sunset", "Sunset"),
    ("ocean", "Ocean"),
    ("forest", "Forest"),
    ("amethyst", "Amethyst"),
    ("mono", "Mono"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeTokens {
    pub name: String,
    pub dark: bool,
    pub square: bool,
    pub uppercase_mono: bool,
    pub grid_lines: bool,
    /// Custom theme spacing scale, 0.8..=1.4. Built-ins use 1.0.
    pub spacing: f32,

    pub window_bg: Color,
    pub toolbar_bg: Color,
    pub sidebar_bg: Color,
    pub sidebar_border: Color,
    pub tab_hover_bg: Color,
    pub tab_active_bg: Color,
    pub tab_text: Color,
    pub tab_text_muted: Color,

    pub page_bg: Color,
    pub page_card_bg: Color,
    pub page_card_border: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_muted: Color,

    pub address_bg: Color,
    pub address_border: Color,
    pub address_text: Color,
    pub address_placeholder: Color,
    pub control_hover: Color,
    pub control_pressed: Color,
    pub divider: Color,

    pub accent: Color,
    pub accent_text: Color,
    pub accent_soft: Color,
    pub gradient_start: Color,
    pub gradient_end: Color,
    pub danger: Color,
    pub grid_line: Color,

    pub radius_window: f32,
    pub radius_card: f32,
    pub radius_tab: f32,
    pub radius_address: f32,
    pub radius_button: f32,
    pub font_sans: String,
    pub font_mono: String,
}

fn c(value: &str) -> Color {
    rune::color::hex(value).expect("valid theme color")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BaseFamily {
    Light,
    Dark,
    Wavestorm,
}

#[derive(Debug, Clone, Copy)]
struct AccentPalette {
    accent: Color,
    accent_text: Color,
    accent_soft: Color,
    gradient_start: Color,
    gradient_end: Color,
}

fn accent_palette(family: BaseFamily, accent: &str) -> Option<AccentPalette> {
    let p = |accent, accent_text, accent_soft, gradient_start, gradient_end| AccentPalette {
        accent: c(accent),
        accent_text: c(accent_text),
        accent_soft: c(accent_soft),
        gradient_start: c(gradient_start),
        gradient_end: c(gradient_end),
    };
    Some(match (family, accent) {
        (BaseFamily::Light, "sunset") => p("#c24d28", "#ffffff", "#f7e3db", "#f2b84b", "#e85d8a"),
        (BaseFamily::Dark, "sunset") => p("#f07a4a", "#161619", "#3a2a24", "#f3c15b", "#f06a9a"),
        (BaseFamily::Wavestorm, "sunset") => {
            p("#ff2e88", "#07070a", "#2a1020", "#ffb347", "#ff2e88")
        }

        (BaseFamily::Light, "ocean") => p("#1f6f8b", "#ffffff", "#dceef5", "#6cc4e0", "#1f6f8b"),
        (BaseFamily::Dark, "ocean") => p("#4fb3d9", "#0b1f27", "#16303a", "#7fd4ee", "#38a6d6"),
        (BaseFamily::Wavestorm, "ocean") => {
            p("#35c4f0", "#05080a", "#0c2630", "#7ad9f5", "#35c4f0")
        }

        (BaseFamily::Light, "forest") => p("#2e6b3f", "#ffffff", "#dcefe0", "#7bc894", "#2e8b57"),
        (BaseFamily::Dark, "forest") => p("#5fbf7a", "#0c1f11", "#173023", "#8bd99f", "#45b56b"),
        (BaseFamily::Wavestorm, "forest") => {
            p("#42d67a", "#050a07", "#0c2615", "#8bf0ae", "#42d67a")
        }

        (BaseFamily::Light, "amethyst") => p("#6d3f9e", "#ffffff", "#ece2f7", "#c4a0f0", "#8b5fd0"),
        (BaseFamily::Dark, "amethyst") => p("#b98cf0", "#1b1026", "#2b1f3d", "#d4b3ff", "#a06ce8"),
        (BaseFamily::Wavestorm, "amethyst") => {
            p("#c06cff", "#0b0512", "#241033", "#e0b0ff", "#c06cff")
        }

        (BaseFamily::Light, "mono") => p("#3f3f46", "#ffffff", "#e4e4e7", "#a1a1aa", "#52525b"),
        (BaseFamily::Dark, "mono") => p("#d4d4d8", "#18181b", "#2e2e33", "#e4e4e7", "#a1a1aa"),
        (BaseFamily::Wavestorm, "mono") => p("#f4f4f5", "#09090b", "#1f1f24", "#c4c4cc", "#a1a1aa"),
        _ => return None,
    })
}

impl ThemeTokens {
    fn family(&self) -> BaseFamily {
        if self.name == "wavestorm" {
            BaseFamily::Wavestorm
        } else if self.dark {
            BaseFamily::Dark
        } else {
            BaseFamily::Light
        }
    }

    /// Apply a built-in accent palette. Unknown accent names leave the base
    /// (sunset) colours unchanged.
    pub fn apply_accent(&mut self, accent: &str) {
        let name = accent.trim().to_ascii_lowercase();
        if let Some(palette) = accent_palette(self.family(), &name) {
            self.accent = palette.accent;
            self.accent_text = palette.accent_text;
            self.accent_soft = palette.accent_soft;
            self.gradient_start = palette.gradient_start;
            self.gradient_end = palette.gradient_end;
        }
    }

    pub fn neutral_light() -> Self {
        Self {
            name: "neutral-light".to_string(),
            dark: false,
            square: false,
            uppercase_mono: false,
            grid_lines: false,
            spacing: 1.0,
            window_bg: c("#f4f4f5"),
            toolbar_bg: c("#f7f7f8"),
            sidebar_bg: c("#ececee"),
            sidebar_border: c("#dcdce1"),
            tab_hover_bg: c("#e2e2e6"),
            tab_active_bg: c("#e4e4e8"),
            tab_text: c("#1c1c1e"),
            tab_text_muted: c("#5e5e66"),
            page_bg: c("#f4f4f5"),
            page_card_bg: c("#ffffff"),
            page_card_border: c("#d4d4da"),
            text: c("#1c1c1e"),
            text_secondary: c("#55555e"),
            text_muted: c("#5e5e68"),
            address_bg: c("#e9e9ec"),
            address_border: c("#e9e9ec"),
            address_text: c("#1c1c1e"),
            address_placeholder: c("#666670"),
            control_hover: c("#e5e5e9"),
            control_pressed: c("#d9d9df"),
            divider: c("#dcdce1"),
            accent: c("#c24d28"),
            accent_text: c("#ffffff"),
            accent_soft: c("#f7e3db"),
            gradient_start: c("#f2b84b"),
            gradient_end: c("#e85d8a"),
            danger: c("#c0362c"),
            grid_line: c("#e4e4e8"),
            radius_window: 10.0,
            radius_card: 8.0,
            radius_tab: 8.0,
            radius_address: 8.0,
            radius_button: 6.0,
            font_sans: "Inter".to_string(),
            font_mono: "ui-monospace".to_string(),
        }
    }

    pub fn neutral_dark() -> Self {
        Self {
            name: "neutral-dark".to_string(),
            dark: true,
            square: false,
            uppercase_mono: false,
            grid_lines: false,
            spacing: 1.0,
            window_bg: c("#1b1b1f"),
            toolbar_bg: c("#222227"),
            sidebar_bg: c("#1e1e23"),
            sidebar_border: c("#30303a"),
            tab_hover_bg: c("#2d2d35"),
            tab_active_bg: c("#383842"),
            tab_text: c("#f1f1f4"),
            tab_text_muted: c("#a4a4b0"),
            page_bg: c("#161619"),
            page_card_bg: c("#17171b"),
            page_card_border: c("#363642"),
            text: c("#f1f1f4"),
            text_secondary: c("#b4b4c0"),
            text_muted: c("#a6a6b2"),
            address_bg: c("#282830"),
            address_border: c("#3d3d4a"),
            address_text: c("#f1f1f4"),
            address_placeholder: c("#a0a0ac"),
            control_hover: c("#30303a"),
            control_pressed: c("#3c3c48"),
            divider: c("#30303a"),
            accent: c("#f07a4a"),
            accent_text: c("#161619"),
            accent_soft: c("#3a2a24"),
            gradient_start: c("#f3c15b"),
            gradient_end: c("#f06a9a"),
            danger: c("#ff6b61"),
            grid_line: c("#2a2a34"),
            radius_window: 10.0,
            radius_card: 8.0,
            radius_tab: 8.0,
            radius_address: 8.0,
            radius_button: 6.0,
            font_sans: "Inter".to_string(),
            font_mono: "ui-monospace".to_string(),
        }
    }

    pub fn wavestorm() -> Self {
        Self {
            name: "wavestorm".to_string(),
            dark: true,
            square: true,
            uppercase_mono: true,
            grid_lines: true,
            spacing: 1.0,
            window_bg: c("#07070a"),
            toolbar_bg: c("#0b0b10"),
            sidebar_bg: c("#09090d"),
            sidebar_border: c("#1c1c28"),
            tab_hover_bg: c("#15151f"),
            tab_active_bg: c("#101018"),
            tab_text: c("#f7f7fb"),
            tab_text_muted: c("#9f9fb0"),
            page_bg: c("#050508"),
            page_card_bg: c("#08080c"),
            page_card_border: c("#222232"),
            text: c("#f7f7fb"),
            text_secondary: c("#b0b0c0"),
            text_muted: c("#88889e"),
            address_bg: c("#0d0d14"),
            address_border: c("#252536"),
            address_text: c("#f7f7fb"),
            address_placeholder: c("#7d7d92"),
            control_hover: c("#171722"),
            control_pressed: c("#222232"),
            divider: c("#1b1b28"),
            accent: c("#ff2e88"),
            accent_text: c("#07070a"),
            accent_soft: c("#2a1020"),
            gradient_start: c("#ffb347"),
            gradient_end: c("#ff2e88"),
            danger: c("#ff5470"),
            grid_line: c("#14141f"),
            radius_window: 0.0,
            radius_card: 0.0,
            radius_tab: 0.0,
            radius_address: 0.0,
            radius_button: 0.0,
            font_sans: "ui-monospace".to_string(),
            font_mono: "ui-monospace".to_string(),
        }
    }
}

pub fn is_builtin_theme(theme_name: &str) -> bool {
    theme_name.eq_ignore_ascii_case("neutral") || theme_name.eq_ignore_ascii_case("wavestorm")
}

pub fn valid_custom_theme_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}

fn dark_for(mode: AppearanceMode, system_dark: bool) -> bool {
    match mode {
        AppearanceMode::System => system_dark,
        AppearanceMode::Light => false,
        AppearanceMode::Dark => true,
    }
}

/// Built-in fallback for a custom theme that is missing or invalid.
pub fn fallback_theme(mode: AppearanceMode, system_dark: bool) -> ThemeTokens {
    if dark_for(mode, system_dark) {
        ThemeTokens::neutral_dark()
    } else {
        ThemeTokens::neutral_light()
    }
}

fn builtin_theme_with_accent(
    theme_name: &str,
    mode: AppearanceMode,
    system_dark: bool,
    accent: &str,
) -> Option<ThemeTokens> {
    let mut tokens = if theme_name.eq_ignore_ascii_case("wavestorm") {
        ThemeTokens::wavestorm()
    } else if theme_name.eq_ignore_ascii_case("neutral") {
        fallback_theme(mode, system_dark)
    } else {
        return None;
    };
    tokens.apply_accent(accent);
    Some(tokens)
}

fn custom_base_theme(
    file: &ThemeFileConfig,
    mode: AppearanceMode,
    system_dark: bool,
) -> ThemeTokens {
    match file.base.as_deref() {
        Some("wavestorm") => ThemeTokens::wavestorm(),
        Some("dark") => ThemeTokens::neutral_dark(),
        // "neutral" (the default) follows the mode/system setting unless the
        // file pins `dark`.
        _ => {
            let dark = file.dark.unwrap_or_else(|| dark_for(mode, system_dark));
            if dark {
                ThemeTokens::neutral_dark()
            } else {
                ThemeTokens::neutral_light()
            }
        }
    }
}

/// Resolve a parsed custom theme file on top of its base theme. The configured
/// built-in accent is applied to the base before explicit theme-file colours
/// override it, so explicit `[colors]` always win.
pub fn resolve_custom_theme(
    name: &str,
    file: &ThemeFileConfig,
    mode: AppearanceMode,
    system_dark: bool,
    accent: &str,
) -> ThemeTokens {
    let mut tokens = custom_base_theme(file, mode, system_dark);
    tokens.apply_accent(accent);
    apply_theme_file(tokens, file, name)
}

fn apply_theme_file(mut tokens: ThemeTokens, file: &ThemeFileConfig, name: &str) -> ThemeTokens {
    if let Some(dark) = file.dark {
        tokens.dark = dark;
    }
    if let Some(square) = file.square {
        tokens.square = square;
    }
    if let Some(uppercase_mono) = file.uppercase_mono {
        tokens.uppercase_mono = uppercase_mono;
    }
    if let Some(grid_lines) = file.grid_lines {
        tokens.grid_lines = grid_lines;
    }
    if let Some(spacing) = file.spacing {
        tokens.spacing = spacing;
    }
    if let Some(font_sans) = &file.font_sans {
        tokens.font_sans = font_sans.clone();
    }
    if let Some(font_mono) = &file.font_mono {
        tokens.font_mono = font_mono.clone();
    }
    for (field, hex) in &file.colors {
        let Some(color) = rune::color::hex(hex) else {
            continue;
        };
        match field.as_str() {
            "window_bg" => tokens.window_bg = color,
            "toolbar_bg" => tokens.toolbar_bg = color,
            "sidebar_bg" => tokens.sidebar_bg = color,
            "sidebar_border" => tokens.sidebar_border = color,
            "tab_hover_bg" => tokens.tab_hover_bg = color,
            "tab_active_bg" => tokens.tab_active_bg = color,
            "tab_text" => tokens.tab_text = color,
            "tab_text_muted" => tokens.tab_text_muted = color,
            "page_bg" => tokens.page_bg = color,
            "page_card_bg" => tokens.page_card_bg = color,
            "page_card_border" => tokens.page_card_border = color,
            "text" => tokens.text = color,
            "text_secondary" => tokens.text_secondary = color,
            "text_muted" => tokens.text_muted = color,
            "address_bg" => tokens.address_bg = color,
            "address_border" => tokens.address_border = color,
            "address_text" => tokens.address_text = color,
            "address_placeholder" => tokens.address_placeholder = color,
            "control_hover" => tokens.control_hover = color,
            "control_pressed" => tokens.control_pressed = color,
            "divider" => tokens.divider = color,
            "accent" => tokens.accent = color,
            "accent_text" => tokens.accent_text = color,
            "accent_soft" => tokens.accent_soft = color,
            "gradient_start" => tokens.gradient_start = color,
            "gradient_end" => tokens.gradient_end = color,
            "danger" => tokens.danger = color,
            "grid_line" => tokens.grid_line = color,
            _ => {}
        }
    }
    for (field, radius) in &file.radii {
        match field.as_str() {
            "radius_window" => tokens.radius_window = *radius,
            "radius_card" => tokens.radius_card = *radius,
            "radius_tab" => tokens.radius_tab = *radius,
            "radius_address" => tokens.radius_address = *radius,
            "radius_button" => tokens.radius_button = *radius,
            _ => {}
        }
    }
    tokens.name = name.to_string();
    tokens
}

/// Read and parse a custom theme file. Errors include the 1-based line for
/// parse/validation failures.
pub fn load_theme_file(path: &Path) -> Result<ThemeFileConfig, String> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read theme file: {error}"))?;
    parse_theme_file(&source).map_err(|error| error.to_string())
}

/// Result form used by state/theme caching; errors carry the file path and
/// line-numbered parse message.
pub fn resolve_theme_detailed(
    theme_name: &str,
    mode: AppearanceMode,
    system_dark: bool,
    themes_dir: &Path,
    accent: &str,
) -> Result<ThemeTokens, String> {
    if let Some(tokens) = builtin_theme_with_accent(theme_name, mode, system_dark, accent) {
        return Ok(tokens);
    }
    if !valid_custom_theme_name(theme_name) {
        return Err(format!("invalid theme name `{theme_name}`"));
    }
    let path = themes_dir.join(format!("{theme_name}.toml"));
    let source = std::fs::read_to_string(&path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            format!("theme file not found: {}", path.display())
        } else {
            format!("cannot read {}: {error}", path.display())
        }
    })?;
    let file = parse_theme_file(&source).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(resolve_custom_theme(
        theme_name,
        &file,
        mode,
        system_dark,
        accent,
    ))
}

pub fn resolve_theme(theme_name: &str, mode: AppearanceMode, system_dark: bool) -> ThemeTokens {
    match builtin_theme_with_accent(theme_name, mode, system_dark, "sunset") {
        Some(tokens) => tokens,
        None => {
            // No config directory is known to this legacy entry point; custom
            // themes fall back to neutral here. State::tokens uses
            // `resolve_theme_with_dir`.
            let mut tokens = fallback_theme(mode, system_dark);
            tokens.apply_accent("sunset");
            tokens
        }
    }
}

/// Resolve a theme name against built-ins and `<themes_dir>/<name>.toml`.
/// Missing or invalid custom theme files fall back to the built-in neutral
/// theme for the current mode; use `resolve_theme_detailed` when the error
/// message is needed (State records it in `theme_error`).
pub fn resolve_theme_with_dir(
    theme_name: &str,
    mode: AppearanceMode,
    system_dark: bool,
    themes_dir: &Path,
) -> ThemeTokens {
    match resolve_theme_detailed(theme_name, mode, system_dark, themes_dir, "sunset") {
        Ok(tokens) => tokens,
        Err(_) => {
            let mut tokens = fallback_theme(mode, system_dark);
            tokens.apply_accent("sunset");
            tokens
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "solene-theme-test-{}-{name}-{id}",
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
    fn resolves_themes_and_modes() {
        assert_eq!(
            resolve_theme("neutral", AppearanceMode::System, false).name,
            "neutral-light"
        );
        assert_eq!(
            resolve_theme("neutral", AppearanceMode::System, true).name,
            "neutral-dark"
        );
        assert_eq!(
            resolve_theme("neutral", AppearanceMode::Light, true).name,
            "neutral-light"
        );
        assert_eq!(
            resolve_theme("neutral", AppearanceMode::Dark, false).name,
            "neutral-dark"
        );
        assert_eq!(
            resolve_theme("wavestorm", AppearanceMode::Light, false).name,
            "wavestorm"
        );
        assert_eq!(ThemeTokens::wavestorm().radius_card, 0.0);
        assert_eq!(ThemeTokens::neutral_light().spacing, 1.0);
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance(), b.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_tokens_meet_wcag_aa_contrast() {
        for t in [
            ThemeTokens::neutral_light(),
            ThemeTokens::neutral_dark(),
            ThemeTokens::wavestorm(),
        ] {
            let pairs = [
                ("text/page", t.text, t.page_bg),
                ("text/card", t.text, t.page_card_bg),
                ("text/toolbar", t.text, t.toolbar_bg),
                ("text/sidebar", t.text, t.sidebar_bg),
                ("tab_text/active", t.tab_text, t.tab_active_bg),
                ("tab_text/sidebar", t.tab_text, t.sidebar_bg),
                ("tab_text_muted/sidebar", t.tab_text_muted, t.sidebar_bg),
                ("tab_text_muted/hover", t.tab_text_muted, t.tab_hover_bg),
                ("text_secondary/card", t.text_secondary, t.page_card_bg),
                ("text_muted/card", t.text_muted, t.page_card_bg),
                ("text_muted/page", t.text_muted, t.page_bg),
                ("text_muted/sidebar", t.text_muted, t.sidebar_bg),
                ("text_muted/toolbar", t.text_muted, t.toolbar_bg),
                ("text_muted/hover", t.text_muted, t.control_hover),
                ("text_muted/pressed", t.text_muted, t.control_pressed),
                ("text_muted/tab_active", t.text_muted, t.tab_active_bg),
                ("address_text/address_bg", t.address_text, t.address_bg),
                (
                    "address_placeholder/address_bg",
                    t.address_placeholder,
                    t.address_bg,
                ),
                ("accent_text/accent", t.accent_text, t.accent),
                ("danger/card", t.danger, t.page_card_bg),
                ("danger/page", t.danger, t.page_bg),
            ];
            for (name, fg, bg) in pairs {
                let ratio = contrast(fg, bg);
                assert!(
                    ratio >= 4.5,
                    "{}: {name} contrast {ratio:.2} is below 4.5",
                    t.name
                );
            }
        }
    }

    #[test]
    fn every_accent_keeps_accent_text_contrast_in_all_bases() {
        for (base, name) in [
            (ThemeTokens::neutral_light(), "neutral-light"),
            (ThemeTokens::neutral_dark(), "neutral-dark"),
            (ThemeTokens::wavestorm(), "wavestorm"),
        ] {
            for (accent, _) in ACCENTS {
                let mut t = base.clone();
                t.apply_accent(accent);
                let ratio = contrast(t.accent_text, t.accent);
                assert!(
                    ratio >= 4.5,
                    "{name}/{accent}: accent_text contrast {ratio:.2} is below 4.5"
                );
                assert!(
                    t.accent_text != t.accent,
                    "{name}/{accent}: invisible accent"
                );
            }
        }
    }

    #[test]
    fn built_in_accents_keep_sunset_exact_and_change_others() {
        let light = ThemeTokens::neutral_light();
        let mut sunset = light.clone();
        sunset.apply_accent("sunset");
        assert_eq!(sunset, light);
        let mut unknown = light.clone();
        unknown.apply_accent("pink");
        assert_eq!(unknown, light);

        for accent in ["ocean", "forest", "amethyst", "mono"] {
            let mut t = ThemeTokens::neutral_light();
            t.apply_accent(accent);
            assert_ne!(t.accent, light.accent, "{accent} should change accent");
            assert_ne!(
                t.gradient_end, light.gradient_end,
                "{accent} should change gradient_end"
            );
            assert_eq!(t.name, "neutral-light", "base identity stays neutral-light");
        }
    }

    #[test]
    fn custom_theme_file_overrides_colors_radii_fonts_flags_and_spacing() {
        let dir = TempDir::new("custom");
        let themes = dir.path.join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(
            themes.join("midnight.toml"),
            r##"base = "dark"
dark = true
square = true
uppercase_mono = true
grid_lines = true
spacing = 1.2

[colors]
window_bg = "#123456"
accent = "#abc123"
accent_text = "#000000"
page_card_bg = "#102030"

[radii]
radius_window = 4.0
radius_card = 2.0
radius_button = 1.0

[fonts]
sans = "Example Sans"
mono = "Example Mono"
"##,
        )
        .unwrap();
        let t = resolve_theme_with_dir("midnight", AppearanceMode::Light, false, &themes);
        assert_eq!(t.name, "midnight");
        assert!(t.dark);
        assert!(t.square);
        assert!(t.uppercase_mono);
        assert!(t.grid_lines);
        assert!((t.spacing - 1.2).abs() < 1e-6);
        assert_eq!(t.window_bg, c("#123456"));
        assert_eq!(t.accent, c("#abc123"));
        assert_eq!(t.accent_text, c("#000000"));
        assert_eq!(t.page_card_bg, c("#102030"));
        assert_eq!(t.radius_window, 4.0);
        assert_eq!(t.radius_card, 2.0);
        assert_eq!(t.radius_button, 1.0);
        assert_eq!(t.font_sans, "Example Sans");
        assert_eq!(t.font_mono, "Example Mono");
        // Unspecified values come from the dark base.
        assert_eq!(t.toolbar_bg, ThemeTokens::neutral_dark().toolbar_bg);

        // Neutral base follows the mode unless dark is pinned.
        std::fs::write(
            themes.join("plain.toml"),
            "[colors]\nwindow_bg = \"#010203\"\n",
        )
        .unwrap();
        let light = resolve_theme_with_dir("plain", AppearanceMode::Light, true, &themes);
        assert_eq!(light.name, "plain");
        assert!(!light.dark);
        assert_eq!(light.window_bg, c("#010203"));
        let dark = resolve_theme_with_dir("plain", AppearanceMode::System, true, &themes);
        assert!(dark.dark);
        assert_eq!(dark.text, ThemeTokens::neutral_dark().text);
    }

    #[test]
    fn bad_custom_theme_falls_back_and_reports_detail() {
        let dir = TempDir::new("bad");
        let themes = dir.path.join("themes");
        std::fs::create_dir_all(&themes).unwrap();
        std::fs::write(
            themes.join("broken.toml"),
            "[colors]\nwindow_bg = \"nope\"\n",
        )
        .unwrap();
        let fallback = resolve_theme_with_dir("broken", AppearanceMode::Dark, false, &themes);
        assert_eq!(fallback.name, "neutral-dark");
        assert_eq!(fallback, ThemeTokens::neutral_dark());

        let error =
            resolve_theme_detailed("broken", AppearanceMode::Dark, false, &themes, "sunset")
                .unwrap_err();
        assert!(error.contains("broken.toml"), "{error}");
        assert!(error.contains("line 2"), "{error}");
        assert!(error.contains("window_bg"), "{error}");

        let missing =
            resolve_theme_detailed("missing", AppearanceMode::Light, false, &themes, "sunset")
                .unwrap_err();
        assert!(missing.contains("missing.toml"), "{missing}");

        let traversal =
            resolve_theme_detailed("../evil", AppearanceMode::Light, false, &themes, "sunset")
                .unwrap_err();
        assert!(traversal.contains("invalid theme name"), "{traversal}");
    }
}
