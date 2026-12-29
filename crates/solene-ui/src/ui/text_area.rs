//! A field for several lines of plain text, such as filter rules.

use rune::{El, TextEdit, Tx, row, text_input};

use super::*;
use crate::shell::{edit, on};
use crate::state::State;

/// Grows to `height` and scrolls after that. The text is code: equal widths,
/// no capitals.
#[allow(clippy::too_many_arguments)]
pub(crate) fn text_area(
    t: &ThemeTokens,
    key: &str,
    name: &str,
    hint: &str,
    value: &TextEdit,
    height: f32,
    slot: impl Fn(&mut State) -> &mut TextEdit + 'static,
    changed: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let code = TextStyle::new(size::SMALL, REGULAR).family(family(t, true));
    let input = text_input(value, code.lh(18.0))
        .key(key.to_string())
        .role("textbox")
        .label(name.to_string())
        .placeholder(hint.to_string(), t.address_placeholder)
        .on_edit(edit(slot))
        .on_input_change(on(changed))
        .color(t.text)
        .w_full()
        .h(height)
        .min_w(0.0);
    let base = row()
        .w_full()
        .px(sp(t, 12.0))
        .py(sp(t, 10.0))
        .fill(t.address_bg)
        .child(input);
    rounded(t, base, t.radius_button)
}
