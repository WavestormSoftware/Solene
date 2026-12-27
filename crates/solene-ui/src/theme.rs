//! Built-in theme tokens for Solene.
//!
//! The gradient is reserved for exactly three places: the loading line, the
//! focus ring, and the selected item in Settings.

use rune::Color;
use solene_core::AppearanceMode;

#[derive(Debug, Clone, PartialEq)]
pub struct ThemeTokens {
    pub name: &'static str,
    pub dark: bool,
    pub square: bool,
    pub uppercase_mono: bool,
    pub grid_lines: bool,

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
    pub font_sans: &'static str,
    pub font_mono: &'static str,
}

fn c(value: &str) -> Color {
    rune::color::hex(value).expect("valid theme color")
}

impl ThemeTokens {
    pub fn neutral_light() -> Self {
        Self {
            name: "neutral-light",
            dark: false,
            square: false,
            uppercase_mono: false,
            grid_lines: false,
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
            address_bg: c("#ffffff"),
            address_border: c("#d4d4da"),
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
            font_sans: "Inter",
            font_mono: "ui-monospace",
        }
    }

    pub fn neutral_dark() -> Self {
        Self {
            name: "neutral-dark",
            dark: true,
            square: false,
            uppercase_mono: false,
            grid_lines: false,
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
            font_sans: "Inter",
            font_mono: "ui-monospace",
        }
    }

    pub fn wavestorm() -> Self {
        Self {
            name: "wavestorm",
            dark: true,
            square: true,
            uppercase_mono: true,
            grid_lines: true,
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
            font_sans: "ui-monospace",
            font_mono: "ui-monospace",
        }
    }
}

pub fn resolve_theme(theme_name: &str, mode: AppearanceMode, system_dark: bool) -> ThemeTokens {
    if theme_name.eq_ignore_ascii_case("wavestorm") {
        return ThemeTokens::wavestorm();
    }
    let dark = match mode {
        AppearanceMode::System => system_dark,
        AppearanceMode::Light => false,
        AppearanceMode::Dark => true,
    };
    if dark {
        ThemeTokens::neutral_dark()
    } else {
        ThemeTokens::neutral_light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
