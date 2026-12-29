//! Text fields.

use rune::{El, KeyEvent, TextEdit, Tx, row, text_input};

use super::*;
use crate::icons;
use crate::shell::{edit, on, on_field_key};
use crate::state::State;

pub(crate) struct Field<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub hint: &'a str,
    pub value: &'a TextEdit,
    pub secret: bool,
    pub error: Option<&'a str>,
}

impl<'a> Field<'a> {
    pub(crate) fn new(key: &'a str, name: &'a str, value: &'a TextEdit) -> Self {
        Self {
            key,
            name,
            hint: "",
            value,
            secret: false,
            error: None,
        }
    }
    pub(crate) fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }
    pub(crate) fn secret(mut self) -> Self {
        self.secret = true;
        self
    }
    pub(crate) fn error(mut self, error: Option<&'a str>) -> Self {
        self.error = error;
        self
    }

    /// `slot` finds the text in the state, `changed` runs after every edit and
    /// `key` sees keys first.
    pub(crate) fn build(
        self,
        t: &ThemeTokens,
        slot: impl Fn(&mut State) -> &mut TextEdit + 'static,
        changed: impl Fn(&mut State, &mut Tx) + 'static,
        key: impl Fn(&mut State, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> El {
        self.build_with(t, None, None, slot, changed, key)
    }

    /// [`Field::build`] with something small at the end, such as a count.
    pub(crate) fn build_trail(
        self,
        t: &ThemeTokens,
        trail: El,
        slot: impl Fn(&mut State) -> &mut TextEdit + 'static,
        changed: impl Fn(&mut State, &mut Tx) + 'static,
        key: impl Fn(&mut State, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> El {
        self.build_with(t, None, Some(trail), slot, changed, key)
    }

    fn build_with(
        self,
        t: &ThemeTokens,
        lead: Option<El>,
        trail: Option<El>,
        slot: impl Fn(&mut State) -> &mut TextEdit + 'static,
        changed: impl Fn(&mut State, &mut Tx) + 'static,
        key: impl Fn(&mut State, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> El {
        let input = text_input(self.value, font(t, size::BODY, REGULAR))
            .key(self.key.to_string())
            .role("textbox")
            .label(self.name.to_string())
            .on_edit(edit(slot))
            .on_input_change(on(changed))
            .on_input_key(on_field_key(key))
            .placeholder(label(t, self.hint), t.address_placeholder)
            .single_line()
            .py(4.0)
            .color(t.text)
            .grow(1.0)
            .min_w(0.0);
        let input = if self.secret { input.secure() } else { input };
        let base = row()
            .h(CONTROL)
            .w_full()
            .pl(sp(t, if lead.is_some() { 10.0 } else { 12.0 }))
            .pr(sp(t, if trail.is_some() { 3.0 } else { 12.0 }))
            .gap(sp(t, 8.0))
            .center_y()
            .fill(t.address_bg)
            .children(lead)
            .child(input)
            .children(trail);
        let base = rounded(t, base, t.radius_button);
        // One shape with and without an error, so that the text keeps the
        // keyboard when the error comes and goes.
        let base = match self.error {
            Some(_) => base.border(1.0, t.danger),
            None => base,
        };
        rune::col().w_full().gap(6.0).child(base).children(
            self.error
                .map(|error| words(t, error, size::SMALL, REGULAR, t.danger).wrap()),
        )
    }
}

/// A search field with a glass in front and a clear button while it has text.
pub(crate) fn search_field(
    t: &ThemeTokens,
    field: Field,
    slot: impl Fn(&mut State) -> &mut TextEdit + Clone + 'static,
    changed: impl Fn(&mut State, &mut Tx) + Clone + 'static,
    key: impl Fn(&mut State, &KeyEvent, &mut Tx) -> bool + 'static,
) -> El {
    let empty = field.value.text.is_empty();
    let name = field.key.to_string();
    let (clear_slot, clear_changed) = (slot.clone(), changed.clone());
    let focus = name.clone();
    let clear = (!empty).then(|| {
        IconButton::new(format!("{name}-clear"), "Clear", &icons::X)
            .small()
            .build(t, move |s, tx| {
                clear_slot(s).clear();
                clear_changed(s, tx);
                tx.focus(focus.clone(), true);
            })
    });
    let glass = glyph(&icons::SEARCH, 14.0, t.text_muted);
    field.build_with(t, Some(glass), clear, slot, changed, key)
}
