//! Embedded SVG icons used by Solene's UI.
//!
//! The toolbar and page icons come from Lucide 1.96.0 (ISC, with Feather-derived
//! glyphs under MIT); see `assets/icons/LICENSE` and `assets/icons/PROVENANCE.md`.
//! The Solene split-sun logo comes from the repository's `solene-logos/` artwork.

use rune::Icon;

macro_rules! lucide {
    ($name:ident, $file:literal) => {
        pub static $name: Icon = Icon::svg(
            stringify!($name),
            include_str!(concat!("../assets/icons/", $file, ".svg")),
        );
    };
}

lucide!(PANEL_LEFT, "panel-left");
lucide!(ARROW_LEFT, "arrow-left");
lucide!(ARROW_RIGHT, "arrow-right");
lucide!(ROTATE_CW, "rotate-cw");
lucide!(LOCK, "lock");
lucide!(GLOBE, "globe");
lucide!(STAR, "star");
lucide!(PUZZLE, "puzzle");
lucide!(USER, "circle-user");
lucide!(ELLIPSIS, "ellipsis");
lucide!(MINUS, "minus");
lucide!(SQUARE, "square");
lucide!(COPY, "copy");
lucide!(X, "x");
lucide!(PLUS, "plus");
lucide!(PIN, "pin");
lucide!(PIN_OFF, "pin-off");
lucide!(SETTINGS, "settings");
lucide!(SHIELD, "shield");
lucide!(TRIANGLE_ALERT, "triangle-exclamation-point");
lucide!(SERVER_CRASH, "server-crash");
lucide!(REFRESH_CW, "refresh-cw");
lucide!(SEARCH, "search");
lucide!(CLOCK, "clock");
lucide!(INFO, "info");

/// Solene's split-sun mark (sunset variant from `solene-logos/`).
pub static SOLENE_LOGO: Icon = Icon::svg(
    "solene-logo",
    include_str!("../../../solene-logos/icon-only/solene-icon-sunset.svg"),
);
