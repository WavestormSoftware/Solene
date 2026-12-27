//! Small shared view helpers: typography, focus rings and icon buttons.

use rune::tok::Family;
use rune::{Color, El, Icon, TextStyle, col, el, icon, row, text};

use crate::state::State;
use crate::theme::ThemeTokens;

pub(crate) const ADDRESS_HEIGHT: f32 = 30.0;
pub(crate) const CONTROL_SIZE: f32 = 32.0;

pub(crate) fn ui_font(t: &ThemeTokens, size: f32, weight: f32) -> TextStyle {
    if t.uppercase_mono {
        TextStyle::new(size, weight)
            .family(Family::Mono)
            .tracking(0.35)
    } else {
        TextStyle::new(size, weight)
    }
}

pub(crate) fn input_font(t: &ThemeTokens, size: f32, weight: f32) -> TextStyle {
    if t.uppercase_mono {
        TextStyle::new(size, weight).family(Family::Mono)
    } else {
        TextStyle::new(size, weight)
    }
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

/// Apply Solene's own gradient focus ring and suppress Rune's default ring.
pub(crate) fn focus_border(
    mut el: El,
    t: &ThemeTokens,
    focused: bool,
    idle_border: Option<Color>,
) -> El {
    el = el.no_focus_ring();
    if focused {
        el = el.border_linear_gradient(
            2.0,
            std::f32::consts::FRAC_PI_2,
            [(0.0, t.gradient_start), (1.0, t.gradient_end)],
        );
    } else if let Some(color) = idle_border {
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
        .on_press(move |s: &mut State, tx: &mut rune::Tx| on_press(s, tx))
        .child(icon(spec.icon, spec.icon_size).color(color).a11y_hidden());
    if let Some(description) = spec.description {
        button = button.description(description);
    }
    if spec.focused {
        focus_border(button, t, true, None)
    } else {
        button.no_focus_ring()
    }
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
        .on_press(move |s: &mut State, tx: &mut rune::Tx| on_press(s, tx));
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
