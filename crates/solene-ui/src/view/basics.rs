//! Dialogs that a page opens.

use rune::{Cx, El, Key, col};
use solene_engine::DialogKind;

use crate::parts::site::clean_site;
use crate::shell::Shell;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, Tone, size, sp};

/// `None` when no page waits for an answer.
pub(crate) fn overlay(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    let dialog = s.dialogs.current_dialog()?;
    let site = s
        .tab_for_view(dialog.view_id)
        .and_then(|tab| s.browser.tab(tab))
        .map(|tab| host_of_url(&tab.url))
        .filter(|host| !host.is_empty())
        .map_or_else(|| "This page".to_string(), |host| clean_site(&host));
    // The page wrote the message, so the title says who is talking.
    let (title, kind, ok, cancel) = match dialog.kind {
        DialogKind::Alert => (format!("{site} says"), "Alert", "OK", "Cancel"),
        DialogKind::Confirm => (format!("{site} asks"), "Confirm", "OK", "Cancel"),
        DialogKind::Prompt => (format!("{site} asks"), "Prompt", "OK", "Cancel"),
        DialogKind::BeforeUnload => (
            "Leave this page?".into(),
            "Leave this page?",
            "Leave",
            "Stay",
        ),
    };
    let mut body = col().w_full().gap(sp(t, 12.0));
    if dialog.kind == DialogKind::BeforeUnload {
        body = body.child(
            ui::dialog_text(t, format!("Changes you made on {site} may be lost."))
                .key("dialog-site"),
        );
    } else if !dialog.message.trim().is_empty() {
        body = body.child(
            ui::plain(
                t,
                dialog.message.clone(),
                size::BODY,
                ui::REGULAR,
                t.text_secondary,
            )
            .key("dialog-message")
            .wrap()
            .max_lines(16)
            .w_full(),
        );
    }
    if dialog.kind == DialogKind::Prompt {
        let field = Field::new("dialog-input", "Response", &dialog.input);
        body = body.child(field.build(
            t,
            |s| s.current_dialog_input_mut(),
            |_, _| {},
            |s, event, tx| {
                if event.key == Key::Escape {
                    s.dismiss_current_dialog(tx);
                } else if ui::is_enter(event) {
                    s.accept_current_dialog(tx);
                } else {
                    return false;
                }
                true
            },
        ));
    }
    let mut actions = Vec::new();
    if dialog.kind != DialogKind::Alert {
        actions.push(ui::button(
            t,
            "dialog-cancel",
            cancel,
            Tone::Normal,
            |s, tx| s.cancel_current_dialog(tx),
        ));
    }
    let accept = ui::button(t, "dialog-ok", ok, Tone::Primary, |s, tx| {
        s.accept_current_dialog(tx)
    });
    actions.push(if dialog.kind == DialogKind::Prompt {
        accept
    } else {
        accept.autofocus()
    });
    Some(ui::question(
        t,
        "dialog-card",
        title,
        format!("{kind} from {site}"),
        body,
        actions,
        |s, tx| s.dismiss_current_dialog(tx),
    ))
}
