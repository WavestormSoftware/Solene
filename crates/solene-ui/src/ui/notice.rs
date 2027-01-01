//! Short messages at the bottom of the window.

use rune::{El, Tx, col, row};

use super::*;
use crate::icons;
use crate::state::State;

/// `offer` stays above them for as long as its page is there.
pub(crate) fn notices(s: &State, t: &ThemeTokens, offer: Option<El>) -> El {
    let mut stack = col().gap(sp(t, 8.0)).items_center().children(offer);
    for notice in &s.notices {
        let id = notice.id;
        let mut card = row()
            .role("status")
            .label(notice.text.clone())
            .min_h(44.0)
            .py(sp(t, 6.0))
            .pl(sp(t, 16.0))
            .pr(sp(t, 6.0))
            .gap(sp(t, 10.0))
            .center_y();
        if let Some(icon) = notice.icon {
            card = card.child(glyph(icon, ICON, t.text_secondary));
        }
        card = card.child(
            plain(t, notice.text.clone(), size::BODY, MEDIUM, t.text)
                .max_w(420.0)
                .wrap()
                .a11y_hidden(),
        );
        if let Some(action) = &notice.action {
            let run = std::rc::Rc::clone(&action.run);
            card = card.child(button(
                t,
                format!("notice-{id}-action"),
                &action.label,
                Tone::Quiet,
                move |s: &mut State, tx: &mut Tx| {
                    s.dismiss_notice(id, tx);
                    run(s, tx);
                },
            ));
        }
        card = card.child(
            IconButton::new(format!("notice-{id}-close"), "Dismiss", &icons::X)
                .small()
                .build(t, move |s: &mut State, tx: &mut Tx| {
                    s.dismiss_notice(id, tx)
                }),
        );
        stack =
            stack.child(popover(t, format!("notice-{id}"), card).transition(
                rune::Transition::offset(0.0, 16.0).combined(rune::Transition::opacity()),
            ));
    }
    col()
        .key("notices")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .items_center()
        .pb(sp(t, 24.0))
        .child(grow())
        .child(stack)
}
