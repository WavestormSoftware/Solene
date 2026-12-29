//! Small shared view helpers: typography, focus rings and icon buttons.

use rune::tok::Family;
use rune::{Color, El, Icon, TextStyle, col, el, icon, row, text};

use crate::state::State;
use crate::theme::ThemeTokens;

pub(crate) const ADDRESS_HEIGHT: f32 = 30.0;
pub(crate) const CONTROL_SIZE: f32 = 32.0;

/// Scale a spacing value by the active theme's spacing factor (0.8..=1.4).
pub(crate) fn sp(t: &ThemeTokens, value: f32) -> f32 {
    value * t.spacing
}

fn family_for(t: &ThemeTokens, mono: bool) -> Family {
    let (name, fallback) = if mono {
        (t.font_mono.trim(), Family::Mono)
    } else {
        (t.font_sans.trim(), Family::Sans)
    };
    if name.is_empty() || name == "Inter" || name == "ui-monospace" {
        fallback
    } else {
        Family::try_intern(name).unwrap_or(fallback)
    }
}

pub(crate) fn ui_font(t: &ThemeTokens, size: f32, weight: f32) -> TextStyle {
    let mono = t.uppercase_mono;
    let style = TextStyle::new(size, weight).family(family_for(t, mono));
    if mono { style.tracking(0.35) } else { style }
}

pub(crate) fn input_font(t: &ThemeTokens, size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(family_for(t, t.uppercase_mono))
}

pub(crate) fn ui_label(value: impl Into<String>, t: &ThemeTokens) -> String {
    let value = value.into();
    if t.uppercase_mono {
        value.to_uppercase()
    } else {
        value
    }
}

pub(crate) fn ui_text(
    content: impl Into<String>,
    t: &ThemeTokens,
    size: f32,
    weight: f32,
    color: Color,
) -> El {
    text(ui_label(content, t))
        .font(ui_font(t, size, weight))
        .color(color)
}

pub(crate) fn radius_for(t: &ThemeTokens, radius: f32) -> f32 {
    if t.square { 0.0 } else { radius }
}

/// Suppress Rune's default focus ring on browser chrome controls while keeping
/// any static idle border (such as the address bar or dialog text input border).
pub(crate) fn focus_border(
    mut el: El,
    _t: &ThemeTokens,
    _focused: bool,
    idle_border: Option<Color>,
) -> El {
    // Leave Rune's keyboard-only focus ring intact; only apply the optional
    // idle border.
    if let Some(color) = idle_border {
        el = el.border(1.0, color);
    }
    el
}

pub(crate) fn tab_initial(title: &str) -> String {
    title
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "•".to_string())
}

pub(crate) fn letter_badge(initial: &str, active: bool, t: &ThemeTokens) -> El {
    let fill = if active {
        t.sidebar_bg
    } else {
        t.control_hover
    };
    let fg = if active { t.tab_text } else { t.tab_text_muted };
    el().size(16.0, 16.0)
        .center()
        .radius(radius_for(t, 4.0))
        .fill(fill)
        .child(
            text(initial.to_string())
                .font(ui_font(t, 9.5, 600.0))
                .color(fg)
                .a11y_hidden(),
        )
}

pub(crate) struct IconButtonSpec {
    pub key: String,
    pub label: String,
    pub icon: &'static Icon,
    pub size: f32,
    pub icon_size: f32,
    pub icon_color: Option<Color>,
    pub enabled: bool,
    pub active: bool,
    pub focused: bool,
    pub description: Option<String>,
}

impl IconButtonSpec {
    pub(crate) fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        icon: &'static Icon,
        focused: bool,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            icon,
            size: CONTROL_SIZE,
            icon_size: 17.0,
            icon_color: None,
            enabled: true,
            active: false,
            focused,
            description: None,
        }
    }

    pub(crate) fn size(mut self, size: f32, icon_size: f32) -> Self {
        self.size = size;
        self.icon_size = icon_size;
        self
    }

    pub(crate) fn icon_color(mut self, color: Color) -> Self {
        self.icon_color = Some(color);
        self
    }

    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(crate) fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub(crate) fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }
}

pub(crate) fn action_button(
    t: &ThemeTokens,
    spec: IconButtonSpec,
    on_press: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    let color = if !spec.enabled {
        t.text_muted
    } else {
        spec.icon_color.unwrap_or(if spec.active {
            t.text
        } else {
            t.text_secondary
        })
    };
    let fill = if spec.active {
        t.control_hover
    } else {
        Color::TRANSPARENT
    };
    let hover = if spec.enabled {
        t.control_hover
    } else {
        Color::TRANSPARENT
    };
    let press = if spec.enabled {
        t.control_pressed
    } else {
        Color::TRANSPARENT
    };
    let mut button = el()
        .key(spec.key)
        .role("button")
        .label(spec.label)
        .size(spec.size, spec.size)
        .center()
        .radius(t.radius_button)
        .fill(fill)
        .hover(hover)
        .press(press)
        .focusable(spec.enabled)
        .disabled(!spec.enabled)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, tx: &mut rune::Tx| {
            on_press(s, tx)
        }))
        .child(icon(spec.icon, spec.icon_size).color(color).a11y_hidden());
    if let Some(description) = spec.description {
        button = button.description(description);
    }
    focus_border(button, t, spec.focused, None)
}

pub(crate) fn primary_button(
    key: impl Into<String>,
    label: impl Into<String>,
    leading_icon: Option<&'static Icon>,
    t: &ThemeTokens,
    focused: bool,
    on_press: impl Fn(&mut State, &mut rune::Tx) + 'static,
) -> El {
    let label = label.into();
    let mut button = row()
        .key(key.into())
        .role("button")
        .label(label.clone())
        .h(32.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius_button)
        .fill(t.control_hover)
        .hover(t.control_pressed)
        .press(t.divider)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, tx: &mut rune::Tx| {
            on_press(s, tx)
        }));
    if let Some(icon_static) = leading_icon {
        button = button.child(icon(icon_static, 15.0).color(t.text).a11y_hidden());
    }
    button = button.child(ui_text(label, t, 12.5, 600.0, t.text).a11y_hidden());
    focus_border(button, t, focused, None)
}

pub(crate) fn skeleton_line(width: f32, height: f32, t: &ThemeTokens) -> El {
    el().w(width)
        .max_w_full()
        .h(height)
        .radius(radius_for(t, height.min(6.0) * 0.5))
        .fill(t.control_hover)
}

pub(crate) fn skeleton_block(height: f32, t: &ThemeTokens) -> El {
    col()
        .w_full()
        .h(height)
        .radius(radius_for(t, 6.0))
        .fill(t.control_hover)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_and_font_tokens_are_applied_to_widget_helpers() {
        let mut t = ThemeTokens::neutral_light();
        assert_eq!(sp(&t, 10.0), 10.0);
        t.spacing = 1.4;
        assert!((sp(&t, 10.0) - 14.0).abs() < 1e-6);

        assert_eq!(ui_font(&t, 12.0, 400.0).family, Family::Sans);
        t.font_sans = "Example Sans".to_string();
        let sans = Family::try_intern("Example Sans").expect("intern sans");
        assert_eq!(ui_font(&t, 12.0, 400.0).family, sans);
        assert_eq!(input_font(&t, 12.0, 400.0).family, sans);

        t.uppercase_mono = true;
        t.font_mono = "Example Mono".to_string();
        let mono = Family::try_intern("Example Mono").expect("intern mono");
        assert_eq!(ui_font(&t, 12.0, 400.0).family, mono);
        assert_eq!(input_font(&t, 12.0, 400.0).family, mono);
        assert!((ui_font(&t, 12.0, 400.0).tracking - 0.35).abs() < 1e-6);
    }

    #[test]
    fn radius_window_is_honoured_by_radius_for() {
        let mut t = ThemeTokens::neutral_light();
        assert_eq!(radius_for(&t, t.radius_window), t.radius_window);
        t.square = true;
        assert_eq!(radius_for(&t, t.radius_window), 0.0);
    }
}
