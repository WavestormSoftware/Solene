//! The colour picker of a page.

use std::f32::consts::{FRAC_PI_2, PI};

use rune::{Color, Drag, El, Key, KeyEvent, TextEdit, Tx, col, el, row};
use solene_engine::EngineCommand;

use super::picker::{self, Answer, KEY, Open as Picker};
use crate::shell::{on, on_drag, on_key};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, Tone, sp};

const W: f32 = 232.0;
const H: f32 = 148.0;
/// Of the whole panel at its tallest.
pub(super) const HEIGHT: f32 = 312.0;
const HUE_H: f32 = 14.0;
const KNOB: f32 = 16.0;
const RECENT: usize = 8;

/// Hue 0..360, saturation and value 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hsv(f32, f32, f32);

impl Hsv {
    fn from_rgb(rgb: u32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes().map(|part| f32::from(part) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let span = max - min;
        let hue = if span == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / span).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / span + 2.0)
        } else {
            60.0 * ((r - g) / span + 4.0)
        };
        Self(hue, if max == 0.0 { 0.0 } else { span / max }, max)
    }

    fn rgb(self) -> u32 {
        let Self(h, s, v) = self;
        let part = |n: f32| {
            let k = (n + h / 60.0).rem_euclid(6.0);
            let value = v - v * s * k.min(4.0 - k).clamp(0.0, 1.0);
            (value * 255.0).round() as u32
        };
        part(5.0) << 16 | part(3.0) << 8 | part(1.0)
    }
}

fn ink(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color::srgb_u8(r, g, b)
}

fn hex(rgb: u32) -> String {
    format!("#{rgb:06x}")
}

fn parse_hex(text: &str) -> Option<u32> {
    let text = text.trim().trim_start_matches('#');
    if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match text.len() {
        6 => u32::from_str_radix(text, 16).ok(),
        3 => {
            let twice: String = text.chars().flat_map(|ch| [ch, ch]).collect();
            u32::from_str_radix(&twice, 16).ok()
        }
        _ => None,
    }
}

pub(super) struct Open {
    now: Hsv,
    field: TextEdit,
}

impl Open {
    pub(super) fn new(color: u32) -> Self {
        let color = color & 0xff_ffff;
        Self {
            now: Hsv::from_rgb(color),
            field: TextEdit::new(hex(color)),
        }
    }

    #[cfg(test)]
    pub(super) fn write(&mut self, text: &str) {
        self.field = TextEdit::new(text);
        self.now = parse_hex(text).map_or(self.now, Hsv::from_rgb);
    }

    pub(super) fn view(&self, t: &ThemeTokens, recent: &[u32]) -> El {
        let Hsv(hue, sat, val) = self.now;
        let rgb = self.now.rgb();
        let knob = |x: f32, y: f32, fill: Color| {
            el().absolute(x - KNOB / 2.0, y - KNOB / 2.0)
                .size(KNOB, KNOB)
                .radius(KNOB / 2.0)
                .fill(fill)
                .border(2.0, Color::WHITE)
                .box_shadow(ui::shadow(0.0, 0.0, 1.0, 0.35))
        };
        let layer = || el().absolute(0.0, 0.0).w_full().h_full();
        let corner = ui::item_radius(t);
        let square = el()
            .key(KEY)
            .role("slider")
            .label("Saturation and brightness")
            .a11y_value(format!(
                "{:.0}% saturation, {:.0}% brightness",
                sat * 100.0,
                val * 100.0
            ))
            .size(W, H)
            .cursor(rune::Cursor::Crosshair)
            .focusable(true)
            .on_key(on_key(square_key))
            .on_drag(on_drag(|s: &mut State, drag: &mut Drag, tx: &mut Tx| {
                if !drag.cancelled {
                    let at = (part(drag.x, drag.w), 1.0 - part(drag.y, drag.h));
                    change(s, |now| Hsv(now.0, at.0, at.1), tx);
                }
            }))
            .child(ui::rounded(
                t,
                layer().fill(ink(Hsv(hue, 1.0, 1.0).rgb())),
                corner,
            ))
            .child(ui::rounded(
                t,
                layer().linear_gradient(
                    FRAC_PI_2,
                    [(0.0, Color::WHITE), (1.0, Color::WHITE.alpha(0.0))],
                ),
                corner,
            ))
            .child(ui::rounded(
                t,
                layer().linear_gradient(PI, [(0.0, Color::BLACK.alpha(0.0)), (1.0, Color::BLACK)]),
                corner,
            ))
            .child(knob(sat * W, (1.0 - val) * H, ink(rgb)));
        let stops: Vec<_> = (0..=6)
            .map(|n| {
                let at = n as f32 / 6.0;
                (at, ink(Hsv(at * 360.0, 1.0, 1.0).rgb()))
            })
            .collect();
        let hues = el()
            .key("color-hue")
            .role("slider")
            .label("Hue")
            .range_value(f64::from(hue.round()), 0.0, 359.0)
            .size(W, HUE_H)
            .radius(ui::radius(t, HUE_H / 2.0))
            .linear_gradient(FRAC_PI_2, stops)
            .focusable(true)
            .on_step(crate::shell::on1(|s: &mut State, by: i32, tx: &mut Tx| {
                let by = by as f32;
                change(
                    s,
                    move |now| Hsv((now.0 + by).rem_euclid(360.0), now.1, now.2),
                    tx,
                );
            }))
            .on_drag(on_drag(|s: &mut State, drag: &mut Drag, tx: &mut Tx| {
                if !drag.cancelled {
                    let hue = part(drag.x, drag.w) * 359.9;
                    change(s, move |now| Hsv(hue, now.1, now.2), tx);
                }
            }))
            .child(knob(
                hue / 360.0 * W,
                HUE_H / 2.0,
                ink(Hsv(hue, 1.0, 1.0).rgb()),
            ));
        let wrong = parse_hex(&self.field.text).is_none();
        let field = Field::new("color-hex", "Hex colour", &self.field)
            .hint("#rrggbb")
            .build(t, slot, |s, _| typed(s), field_key);
        let swatch = el()
            .size(ui::CONTROL, ui::CONTROL)
            .fill(ink(rgb))
            .border(1.0, t.divider);
        let mut body = col()
            .role("dialog")
            .label("Choose a colour")
            .padding(sp(t, 12.0))
            .gap(sp(t, 12.0))
            .child(square)
            .child(hues)
            .child(
                row()
                    .w(W)
                    .gap(sp(t, 8.0))
                    .child(ui::rounded(t, swatch, t.radius_button))
                    .child(field.grow(1.0).min_w(0.0)),
            );
        if !recent.is_empty() {
            let dots = recent.iter().map(|&rgb| {
                let dot = el()
                    .key(format!("color-recent-{rgb:06x}"))
                    .role("button")
                    .label(hex(rgb))
                    .size(20.0, 20.0)
                    .fill(ink(rgb))
                    .border(1.0, t.divider)
                    .focusable(true)
                    .press_on_return()
                    .press_scale(0.92)
                    .on_press(on(move |s: &mut State, tx: &mut Tx| {
                        change(s, move |_| Hsv::from_rgb(rgb), tx);
                    }));
                ui::rounded(t, dot, 6.0)
            });
            body = body.child(row().w(W).gap(sp(t, 10.0)).children(dots));
        }
        body.child(
            row()
                .w(W)
                .gap(sp(t, 8.0))
                .child(ui::grow())
                .child(ui::button(
                    t,
                    "color-cancel",
                    "Cancel",
                    Tone::Quiet,
                    picker::cancel,
                ))
                .child(ui::button_if(
                    t,
                    "color-done",
                    "Choose",
                    Tone::Primary,
                    !wrong,
                    done,
                )),
        )
    }
}

fn part(at: f32, of: f32) -> f32 {
    (at / of.max(1.0)).clamp(0.0, 1.0)
}

/// Another colour, shown on the page at once.
fn change(s: &mut State, to: impl FnOnce(Hsv) -> Hsv, _tx: &mut Tx) {
    let Some((_, Picker::Color(open))) = picker::open_mut(s) else {
        return;
    };
    open.now = to(open.now);
    open.field = TextEdit::new(hex(open.now.rgb()));
    preview(s);
}

fn preview(s: &mut State) {
    let Some((view_id, Picker::Color(open))) = picker::open_mut(s) else {
        return;
    };
    let color = Some(open.now.rgb());
    s.tell(|request_id| EngineCommand::AnswerColor {
        request_id,
        view_id,
        color,
        done: false,
    });
}

fn slot(s: &mut State) -> &mut TextEdit {
    // An edit can arrive after the picker closed; it lands in the spare one.
    let open = picker::active(s).and_then(|view| s.parts.tools.pickers.get_mut(&view));
    match open {
        Some((_, Picker::Color(open))) => &mut open.field,
        _ => &mut s.parts.tools.spare,
    }
}

fn typed(s: &mut State) {
    let Some((_, Picker::Color(open))) = picker::open_mut(s) else {
        return;
    };
    if let Some(rgb) = parse_hex(&open.field.text) {
        open.now = Hsv::from_rgb(rgb);
        preview(s);
    }
}

fn done(s: &mut State, tx: &mut Tx) {
    let Some((_, Picker::Color(open))) = picker::open_mut(s) else {
        return;
    };
    let rgb = open.now.rgb();
    let recent = &mut s.parts.tools.colors;
    recent.retain(|old| *old != rgb);
    recent.insert(0, rgb);
    recent.truncate(RECENT);
    picker::answer(s, Answer::Color(Some(rgb)), tx);
}

fn square_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let by = if event.mods.shift { 0.1 } else { 0.01 };
    let (x, y) = match event.key {
        Key::Left => (-by, 0.0),
        Key::Right => (by, 0.0),
        Key::Up => (0.0, by),
        Key::Down => (0.0, -by),
        Key::Enter => {
            done(s, tx);
            return true;
        }
        _ => return false,
    };
    let to = move |Hsv(h, s, v): Hsv| Hsv(h, (s + x).clamp(0.0, 1.0), (v + y).clamp(0.0, 1.0));
    change(s, to, tx);
    true
}

fn field_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Key::Enter = event.key else { return false };
    if let Some((_, Picker::Color(open))) = picker::open_mut(s)
        && parse_hex(&open.field.text).is_some()
    {
        done(s, tx);
    }
    true
}

pub(super) fn scene(s: &mut State) {
    super::scene_page(s, 12);
    s.parts.tools.colors = vec![0xff_7a59, 0x2f_80ed, 0x27_ae60, 0xf2_c94c];
    s.handle_engine_event(solene_engine::EngineEvent::ColorRequested {
        view_id: solene_core::ViewId::new(12),
        color: 0x2f_80ed,
    });
    if let Some((at, _)) = s.parts.tools.pickers.get_mut(&solene_core::ViewId::new(12)) {
        *at = (220.0, 160.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_way_through_hue() {
        for rgb in (0..=0xff_ffff)
            .step_by(4_099)
            .chain([0, 0xff_ffff, 0xff_0000])
        {
            assert_eq!(Hsv::from_rgb(rgb).rgb(), rgb, "{rgb:06x}");
        }
    }

    #[test]
    fn hex_reads_short_and_long_and_nothing_else() {
        assert_eq!(parse_hex(" #ff8000 "), Some(0xff_8000));
        assert_eq!(parse_hex("f80"), Some(0xff_8800));
        for wrong in ["", "#ff80", "#ggg", "+12345", "#ff80001"] {
            assert_eq!(parse_hex(wrong), None, "{wrong}");
        }
    }
}
