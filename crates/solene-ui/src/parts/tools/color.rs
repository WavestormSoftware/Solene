//! The colour picker of a page.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row};
use solene_engine::EngineCommand;

use super::picker::{self, Answer, KEY, Open as Picker};
use crate::shell::on;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, Hsv, SPECTRUM as W, Tone, hex, parse_hex, rgb_color, sp};

/// Of the whole panel at its tallest.
pub(super) const HEIGHT: f32 = 312.0;
const RECENT: usize = 8;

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
        let rgb = self.now.rgb();
        let [square, hues] = ui::spectrum(t, [KEY, "color-hue"], self.now, change, done);
        let wrong = parse_hex(&self.field.text).is_none();
        let field = Field::new("color-hex", "Hex colour", &self.field)
            .hint("#rrggbb")
            .build(t, slot, |s, _| typed(s), field_key);
        let swatch = el()
            .size(ui::CONTROL, ui::CONTROL)
            .fill(rgb_color(rgb))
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
                    .fill(rgb_color(rgb))
                    .border(1.0, t.divider)
                    .focusable(true)
                    .press_on_return()
                    .press_scale(0.92)
                    .on_press(on(move |s: &mut State, tx: &mut Tx| {
                        change(s, &|_| Hsv::from_rgb(rgb), tx);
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

/// Another colour, shown on the page at once.
fn change(s: &mut State, to: &dyn Fn(Hsv) -> Hsv, _tx: &mut Tx) {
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
