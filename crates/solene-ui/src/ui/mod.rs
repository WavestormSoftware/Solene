//! The component library. Screens build from these parts and never style their
//! own buttons, rows or surfaces. `docs/design.md` holds the reasoning.
//!
//! Handlers take the state of the window they run in; the parts wrap them for
//! the shell.

mod color;
mod controls;
mod field;
mod list;
mod menu;
mod notice;
mod surface;
mod text_area;

pub(crate) use color::*;
pub(crate) use controls::*;
pub(crate) use field::*;
pub(crate) use list::*;
pub(crate) use menu::*;
pub(crate) use notice::*;
pub(crate) use surface::*;
pub(crate) use text_area::*;

use rune::tok::Family;
use rune::{Color, El, Icon, TextStyle, el, icon, text};

use crate::theme::ThemeTokens;

/// The type scale. Nothing in the interface uses another size.
pub(crate) mod size {
    /// Badges and keycaps.
    pub(crate) const TINY: f32 = 11.0;
    /// Notes under a setting, secondary columns.
    pub(crate) const SMALL: f32 = 12.0;
    /// Everything you can click.
    pub(crate) const BODY: f32 = 13.0;
    /// Fields and reading text in the shell.
    pub(crate) const LARGE: f32 = 15.0;
    /// A line that stands on its own, such as the date on the start page.
    pub(crate) const SUBTITLE: f32 = 16.0;
    /// Dialog and card titles.
    pub(crate) const TITLE: f32 = 20.0;
}

pub(crate) const ICON: f32 = 16.0;
pub(crate) const REGULAR: f32 = 400.0;
pub(crate) const MEDIUM: f32 = 500.0;
pub(crate) const STRONG: f32 = 600.0;

/// Space on the 4 px grid, scaled by the theme.
pub(crate) fn sp(t: &ThemeTokens, value: f32) -> f32 {
    value * t.spacing
}

pub(crate) fn family(t: &ThemeTokens, mono: bool) -> Family {
    let (name, fallback) = if mono {
        (t.font_mono.trim(), Family::Mono)
    } else {
        (t.font_sans.trim(), Family::Sans)
    };
    if matches!(name, "" | "Inter" | "ui-monospace") {
        fallback
    } else {
        Family::try_intern(name).unwrap_or(fallback)
    }
}

pub(crate) fn font(t: &ThemeTokens, size: f32, weight: f32) -> TextStyle {
    let style = TextStyle::new(size, weight).family(family(t, t.uppercase_mono));
    if t.uppercase_mono {
        style.tracking(0.35)
    } else if size >= size::TITLE {
        // Large Inter needs to close up.
        style.tracking(-size * 0.024)
    } else {
        style
    }
}

/// Labels go uppercase when a theme asks for it. Text the user wrote never does; use
/// [`plain`] for that.
pub(crate) fn label(t: &ThemeTokens, value: impl Into<String>) -> String {
    let value = value.into();
    if t.uppercase_mono {
        value.to_uppercase()
    } else {
        value
    }
}

/// An interface label.
pub(crate) fn words(
    t: &ThemeTokens,
    value: impl Into<String>,
    size: f32,
    weight: f32,
    color: Color,
) -> El {
    text(label(t, value))
        .font(font(t, size, weight))
        .color(color)
}

/// Page titles, addresses and other text that isn't ours.
pub(crate) fn plain(
    t: &ThemeTokens,
    value: impl Into<String>,
    size: f32,
    weight: f32,
    color: Color,
) -> El {
    text(value.into()).font(font(t, size, weight)).color(color)
}

/// Numbers that change while you look at them.
pub(crate) fn number(
    t: &ThemeTokens,
    value: impl Into<String>,
    size: f32,
    weight: f32,
    color: Color,
) -> El {
    plain(t, value, size, weight, color).font_features([(*b"tnum", 1)])
}

/// An icon with the one stroke: 1.5 px at every size.
pub(crate) fn glyph(which: &'static Icon, size: f32, color: Color) -> El {
    icon(which, size)
        .icon_stroke_scale(1.5 * 24.0 / (size * 2.0))
        .color(color)
        .a11y_hidden()
}

pub(crate) fn radius(t: &ThemeTokens, value: f32) -> f32 {
    if t.square { 0.0 } else { value }
}

/// A shape with this corner, continuous where the theme is round.
pub(crate) fn rounded(t: &ThemeTokens, element: El, value: f32) -> El {
    let r = radius(t, value);
    if r > 0.0 {
        element.radius(r).continuous_corners()
    } else {
        element.radius(0.0)
    }
}

/// Fills the free space in a row.
pub(crate) fn grow() -> El {
    el().grow(1.0)
}
