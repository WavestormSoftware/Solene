//! A box you tick: a choice that goes along with a button.

use rune::{El, Tx, el, row};

use super::*;
use crate::icons;
use crate::shell::on;
use crate::state::State;

pub(crate) fn checkbox(
    t: &ThemeTokens,
    key: impl Into<String>,
    name: impl Into<String>,
    is_on: bool,
    set: impl Fn(&mut State, bool, &mut Tx) + 'static,
) -> El {
    let name = name.into();
    let mark = el()
        .size(16.0, 16.0)
        .center()
        .radius(radius(t, 4.5))
        .fill(if is_on {
            t.accent
        } else {
            rune::Color::TRANSPARENT
        })
        .border(
            1.0,
            if is_on {
                t.accent
            } else {
                t.text.alpha(0.34)
            },
        )
        .children(is_on.then(|| glyph(&icons::CHECK, 12.0, t.accent_text)));
    let base = row()
        .key(key.into())
        .role("checkbox")
        .label(name.clone())
        .checked(is_on)
        .min_h(SMALL_CONTROL)
        .gap(sp(t, 8.0))
        .center_y()
        .focusable(true)
        .press_on_return()
        .on_press(on(move |s, tx| {
            set(s, !is_on, tx);
            tx.motion(s.motion().quick());
        }));
    rounded(t, base, 6.0).child(mark).child(
        words(t, name, size::BODY, REGULAR, t.text_secondary)
            .wrap()
            .min_w(0.0)
            .a11y_hidden(),
    )
}
