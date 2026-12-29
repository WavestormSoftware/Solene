//! The name of a group, edited in its own row.

use rune::{El, Key, KeyEvent, TextEdit, Tx, el, row, text_input};
use solene_store::TabGroup;

use super::layout::{Form, Frame};
use crate::shell::{edit, on_key, on1};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, STRONG, size};

const FIELD: &str = "group-name";

impl State {
    pub(super) fn rename_group(&mut self, id: i64, tx: &mut Tx) {
        let known = self.store.groups().get(id);
        let mut text = TextEdit::default();
        text.text = known.map(|group| group.name).unwrap_or_default();
        let end = text.text.len();
        text.set_selection(0, end);
        let ui = &mut self.parts.tabs;
        ui.renaming = Some(id);
        ui.name = text;
        // The field exists after this frame.
        self.pending_focus = Some(FIELD.to_string());
        tx.motion(self.motion().quick());
    }

    fn end_rename(&mut self, keep: bool, tx: &mut Tx) {
        let Some(id) = self.parts.tabs.renaming.take() else {
            return;
        };
        if keep {
            let name = self.parts.tabs.name.text.trim().to_string();
            self.change_group(id, |group| group.name = name);
        }
        tx.motion(self.motion().quick());
    }
}

pub(super) fn field(
    s: &State,
    t: &ThemeTokens,
    group: &TabGroup,
    rect: [f32; 4],
    frame: Frame,
) -> El {
    let small = frame.form == Form::Top;
    let input = text_input(&s.parts.tabs.name, ui::font(t, size::SMALL, STRONG))
        .key(FIELD)
        .role("textbox")
        .label("Group name")
        .on_edit(edit(|s| &mut s.parts.tabs.name))
        .on_input_key(on_key(|s: &mut State, event: &KeyEvent, tx| {
            match event.key {
                Key::Enter => s.end_rename(true, tx),
                Key::Escape => s.end_rename(false, tx),
                _ => return false,
            }
            true
        }))
        .on_focus_change(on1(|s: &mut State, focused: bool, tx| {
            if !focused {
                s.end_rename(true, tx);
            }
        }))
        .placeholder(ui::label(t, "Name"), t.address_placeholder)
        .single_line()
        .no_focus_ring()
        .color(t.tab_text)
        .grow(1.0)
        .min_w(0.0);
    let ink = super::groups::colour(t, &group.colour);
    let base = row()
        .key(format!("group-{}", group.id))
        .absolute(rect[0], rect[1])
        .size(rect[2], rect[3])
        .px(if small { 10.0 } else { 12.0 })
        .gap(if small { 7.0 } else { 14.0 })
        .center_y()
        .fill(t.address_bg)
        .child(
            el().size(8.0, 8.0)
                .radius(ui::radius(t, 4.0))
                .fill(ink)
                .a11y_hidden(),
        )
        .child(input);
    ui::rounded(t, base, t.radius_tab)
}
