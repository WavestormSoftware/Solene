//! Things you press, slide and switch.

use rune::{Color, El, Icon, KeyEvent, Phase, Shadow, Side, Tx, el, row};

use super::*;
use crate::icons;
use crate::shell::{on, on_drag};
use crate::state::State;

pub(crate) const CONTROL: f32 = 32.0;
pub(crate) const SMALL_CONTROL: f32 = 26.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    /// The one action a dialog is about.
    Primary,
    Normal,
    /// No surface until hovered.
    Quiet,
    Danger,
}

/// Rest, hover, press, focus and disabled, the same for everything pressable.
pub(crate) fn pressable(t: &ThemeTokens, element: El, rest: Color, enabled: bool) -> El {
    let element = element
        .fill(rest)
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return();
    if enabled {
        element.hover(t.control_hover).press(t.control_pressed)
    } else {
        element.opacity(0.4)
    }
}

pub(crate) fn button(
    t: &ThemeTokens,
    key: impl Into<String>,
    name: impl Into<String>,
    tone: Tone,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    button_if(t, key, name, tone, true, press)
}

pub(crate) fn button_if(
    t: &ThemeTokens,
    key: impl Into<String>,
    name: impl Into<String>,
    tone: Tone,
    enabled: bool,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let name = name.into();
    let (fill, ink) = match tone {
        Tone::Primary => (t.accent, t.accent_text),
        Tone::Danger => (t.danger, if t.dark { t.accent_text } else { Color::WHITE }),
        Tone::Normal => (t.address_bg, t.text),
        Tone::Quiet => (Color::TRANSPARENT, t.text_secondary),
    };
    let base = row()
        .key(key.into())
        .role("button")
        .label(name.clone())
        .h(CONTROL)
        .px(sp(t, 14.0))
        .center();
    let base = pressable(t, rounded(t, base, t.radius_button), fill, enabled);
    let base = if enabled && matches!(tone, Tone::Primary | Tone::Danger) {
        // A solid button gets lighter or darker, it doesn't turn grey.
        let pole = if t.dark { Color::WHITE } else { Color::BLACK };
        base.hover(crate::theme::blend(pole.alpha(0.10), fill))
            .press(crate::theme::blend(pole.alpha(0.18), fill))
    } else if enabled && tone == Tone::Normal {
        base.hover(t.control_pressed)
    } else {
        base
    };
    base.press_scale(0.97)
        .on_press(on(press))
        .child(words(t, name, size::BODY, MEDIUM, ink).a11y_hidden())
}

/// An icon that does something. The tooltip carries the name and the shortcut.
pub(crate) struct IconButton {
    pub key: String,
    pub name: String,
    pub icon: &'static Icon,
    pub size: f32,
    pub enabled: bool,
    /// Its menu or panel is open, or what it switches is on.
    pub active: bool,
    pub color: Option<Color>,
    /// It lies on the toolbar or beside the tabs, which have their own ink.
    pub shell: bool,
    pub keys: Option<String>,
    pub side: Side,
}

impl IconButton {
    pub(crate) fn new(
        key: impl Into<String>,
        name: impl Into<String>,
        icon: &'static Icon,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            icon,
            size: CONTROL,
            enabled: true,
            active: false,
            color: None,
            shell: false,
            keys: None,
            side: Side::Bottom,
        }
    }

    /// Show the shortcut of `action` in the tooltip.
    pub(crate) fn action(mut self, s: &State, action: &str) -> Self {
        self.keys = s.shortcut_label(action);
        self
    }
    pub(crate) fn small(mut self) -> Self {
        self.size = SMALL_CONTROL;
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
    pub(crate) fn on_shell(mut self, shell: bool) -> Self {
        self.shell = shell;
        self
    }
    pub(crate) fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
    pub(crate) fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub(crate) fn build(
        self,
        t: &ThemeTokens,
        press: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let rest = if self.active {
            t.control_pressed
        } else {
            Color::TRANSPARENT
        };
        let ink = self.color.unwrap_or(match (self.shell, self.active) {
            (true, true) => t.tab_text,
            (true, false) => t.tab_text_muted,
            (false, true) => t.text,
            (false, false) => t.text_secondary,
        });
        let corner = if self.size < CONTROL {
            t.radius_button * 0.8
        } else {
            t.radius_button
        };
        let icon_size = if self.size < CONTROL { 14.0 } else { ICON };
        let base = el()
            .key(self.key)
            .role("button")
            .label(self.name.clone())
            .size(self.size, self.size)
            .center();
        let base = pressable(t, rounded(t, base, corner), rest, self.enabled)
            .press_scale(0.94)
            .on_press(on(press))
            .child(glyph(self.icon, icon_size, ink));
        tooltip(t, base, self.name, self.keys, self.side)
    }
}

/// A name with an optional shortcut, after a short wait.
pub(crate) fn tooltip(
    t: &ThemeTokens,
    element: El,
    name: String,
    keys: Option<String>,
    side: Side,
) -> El {
    let element = element.help(label(t, name)).help_side(side);
    match keys {
        Some(keys) => element.help_keys(split_keys(&keys)),
        None => element,
    }
}

/// "Ctrl+Shift+T" as separate caps. The `+` key itself stays whole.
pub(crate) fn split_keys(shortcut: &str) -> Vec<String> {
    let (rest, plus) = match shortcut.strip_suffix("++") {
        Some(rest) => (rest, true),
        None => (shortcut, false),
    };
    let mut keys: Vec<String> = rest.split('+').map(str::to_string).collect();
    if plus {
        keys.push("+".to_string());
    }
    keys
}

pub(crate) fn switch(
    t: &ThemeTokens,
    key: impl Into<String>,
    name: impl Into<String>,
    is_on: bool,
    set: impl Fn(&mut State, bool, &mut Tx) + 'static,
) -> El {
    let (w, h, pad) = (40.0, 24.0, 3.0);
    let knob = h - pad * 2.0;
    let track = if is_on { t.accent } else { t.text.alpha(0.22) };
    let knob_fill = if is_on { t.accent_text } else { Color::WHITE };
    el().key(key.into())
        .role("switch")
        .label(name.into())
        .checked(is_on)
        .size(w, h)
        .radius(radius(t, h / 2.0))
        .fill(track)
        .focusable(true)
        .press_on_return()
        .on_press(on(move |s, tx| {
            set(s, !is_on, tx);
            tx.motion(s.motion().quick());
        }))
        .child(
            el().absolute(if is_on { w - knob - pad } else { pad }, pad)
                .size(knob, knob)
                .radius(radius(t, knob / 2.0))
                .fill(knob_fill)
                .box_shadow(shadow(1.0, 2.0, 0.0, 0.18)),
        )
}

/// A few choices, all visible. The marker slides to the chosen one.
pub(crate) fn segmented(
    t: &ThemeTokens,
    key: &str,
    name: impl Into<String>,
    options: &[(&'static str, &'static str)],
    current: &str,
    pick: impl Fn(&mut State, &'static str, &mut Tx) + Clone + 'static,
) -> El {
    let pad = 3.0;
    let corner = t.radius_button;
    let mut group = row()
        .key(key.to_string())
        .role("radiogroup")
        .label(name.into())
        .padding(pad)
        .fill(t.address_bg)
        .focus_group();
    group = rounded(t, group, corner);
    for &(value, title) in options {
        let selected = value == current;
        let pick = pick.clone();
        let mut cell = row()
            .key(format!("{key}-{value}"))
            .role("radio")
            .label(title)
            .checked(selected)
            .h(26.0)
            .px(sp(t, 12.0))
            .center()
            .focusable(true)
            .press_on_return()
            .on_press(on(move |s, tx| {
                pick(s, value, tx);
                tx.motion(s.motion().quick());
            }));
        cell = rounded(t, cell, corner - pad);
        if selected {
            let marker = if t.dark {
                Color::WHITE.alpha(0.16)
            } else {
                Color::WHITE
            };
            let mark = el()
                .key(format!("{key}-marker"))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .fill(marker);
            cell = cell.child(rounded(t, mark, corner - pad).matched(format!("{key}-marker")));
        } else {
            cell = cell.hover(t.control_hover);
        }
        let ink = if selected { t.text } else { t.text_secondary };
        group = group.child(cell.child(words(t, title, size::BODY, MEDIUM, ink).a11y_hidden()));
    }
    group
}

pub(crate) struct Slide {
    pub value: i64,
    pub min: i64,
    pub max: i64,
    pub step: i64,
    pub unit: &'static str,
}

impl Slide {
    fn snap(&self, value: f64) -> i64 {
        let step = self.step.max(1);
        let steps = ((value - self.min as f64) / step as f64).round() as i64;
        (self.min + steps * step).clamp(self.min, self.max)
    }
}

pub(crate) fn slider(
    t: &ThemeTokens,
    key: impl Into<String>,
    name: impl Into<String>,
    slide: Slide,
    set: impl Fn(&mut State, i64, &mut Tx) + Clone + 'static,
) -> El {
    let (w, knob) = (168.0, 16.0);
    let span = (slide.max - slide.min).max(1) as f32;
    let at = ((slide.value - slide.min) as f32 / span).clamp(0.0, 1.0) * (w - knob);
    let (min, max, step) = (slide.min, slide.max, slide.step.max(1));
    let shown = format!("{}{}", slide.value, slide.unit);
    let value = slide.value;
    let (drag, keys) = (set.clone(), set);
    let track = |width: f32, color: Color| {
        el().absolute(0.0, 9.0)
            .size(width, 4.0)
            .radius(radius(t, 2.0))
            .fill(color)
    };
    let bar = el()
        .key(key.into())
        .role("slider")
        .label(name.into())
        .range_value(value as f64, min as f64, max as f64)
        .range_step(step as f64)
        .size(w, 22.0)
        .focusable(true)
        .on_step(on1_step(move |s, by, tx| {
            keys(s, (value + i64::from(by) * step).clamp(min, max), tx);
        }))
        .on_drag(on_drag(move |s, d, tx| {
            if d.cancelled {
                if d.phase == Phase::Up {
                    drag(s, value, tx);
                }
                return;
            }
            let part = ((d.x - knob / 2.0) / (d.w - knob)).clamp(0.0, 1.0);
            drag(s, slide.snap(min as f64 + f64::from(part * span)), tx);
        }))
        .child(track(w, t.text.alpha(0.16)))
        .child(track(at + knob / 2.0, t.accent))
        .child(
            el().absolute(at, 3.0)
                .size(knob, knob)
                .radius(radius(t, knob / 2.0))
                .fill(if t.square { t.accent } else { Color::WHITE })
                .box_shadow(shadow(0.0, 0.0, 0.5, 0.18))
                .box_shadow(shadow(1.0, 3.0, 0.0, 0.22)),
        );
    row().gap(sp(t, 12.0)).center_y().child(bar).child(
        number(t, shown, size::SMALL, MEDIUM, t.text_secondary)
            .min_w(40.0)
            .a11y_hidden(),
    )
}

fn on1_step(
    f: impl Fn(&mut State, i32, &mut Tx) + 'static,
) -> impl Fn(&mut crate::shell::Shell, i32, &mut Tx) + 'static {
    crate::shell::on1(f)
}

/// One of many: shows the choice and opens a list under itself.
pub(crate) fn select(
    t: &ThemeTokens,
    key: &str,
    name: impl Into<String>,
    options: Vec<(String, String)>,
    current: &str,
    open: bool,
    pick: impl Fn(&mut State, &str, &mut Tx) + Clone + 'static,
) -> El {
    let title = options
        .iter()
        .find(|(value, _)| value == current)
        .map_or_else(
            || current.to_string(),
            |(_, title)| title.trim().to_string(),
        );
    let id = key.to_string();
    let list = format!("{key}-list");
    let toggle = id.clone();
    let chosen = format!("{key}-option-{current}");
    let trigger = row()
        .key(id.clone())
        .role("combobox")
        .label(name.into())
        .a11y_value(title.clone())
        .expanded(open)
        .h(CONTROL)
        .pl(sp(t, 12.0))
        .pr(sp(t, 8.0))
        .gap(sp(t, 8.0))
        .center_y()
        .on_press(on(move |s, tx| {
            s.toggle_popover(&toggle, tx);
            if !open {
                tx.focus(chosen.clone(), tx.by_keys());
            }
        }));
    let mut trigger = pressable(t, rounded(t, trigger, t.radius_button), t.address_bg, true)
        .hover(t.control_pressed)
        .child(
            words(t, title, size::BODY, MEDIUM, t.text)
                .max_w(220.0)
                .truncate()
                .a11y_hidden(),
        )
        .child(glyph(&icons::CHEVRON_DOWN, 14.0, t.text_muted));
    if open {
        let mut items = Menu::new(t, list).width(sp(t, 232.0));
        for (value, title) in options {
            let chosen = value == current;
            let pick = pick.clone();
            items = items.check(
                format!("{key}-option-{value}"),
                title,
                chosen,
                move |s, tx| {
                    s.close_popover(tx);
                    pick(s, &value, tx);
                },
            );
        }
        trigger = trigger.portal(
            super::ROOT,
            items
                .build()
                .anchored_fit(id, Side::Bottom, rune::Align::End, 4.0)
                .modal_tx(true, on(|s: &mut State, tx: &mut Tx| s.close_popover(tx))),
        );
    }
    trigger
}

/// A small key drawn as a key.
pub(crate) fn keycaps(t: &ThemeTokens, shortcut: &str) -> El {
    row()
        .gap(3.0)
        .children(split_keys(shortcut).into_iter().map(|key| {
            let cap = row()
                .h(20.0)
                .min_w(20.0)
                .px(6.0)
                .center()
                .fill(t.address_bg)
                .child(plain(t, key, size::TINY, MEDIUM, t.text_secondary));
            rounded(t, cap, 5.0)
        }))
}

pub(crate) fn shadow(y: f32, blur: f32, spread: f32, alpha: f32) -> Shadow {
    Shadow {
        x: 0.0,
        y,
        blur,
        spread,
        color: Color::BLACK.alpha(alpha),
        inset: false,
    }
}

#[allow(unused)]
pub(crate) fn is_enter(ev: &KeyEvent) -> bool {
    matches!(ev.key, rune::Key::Enter)
}
