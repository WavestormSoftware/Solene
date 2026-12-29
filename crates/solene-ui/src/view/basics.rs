//! Dialogs that a page opens.

use rune::{Color, Cx, El, Key, KeyEvent, Tx, col, el, row, text, text_input};
use solene_engine::DialogKind;

use crate::shell::Shell;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, input_font, ui_font, ui_text};

fn dialog_button(
    t: &ThemeTokens,
    key: &'static str,
    label: &'static str,
    primary: bool,
    focused: bool,
    autofocus: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let fill = if primary { t.accent } else { t.control_hover };
    let hover = if primary {
        t.accent.alpha(0.9)
    } else {
        t.control_pressed
    };
    let press = if primary {
        t.accent.alpha(0.8)
    } else {
        t.divider
    };
    let text_color = if primary { t.accent_text } else { t.text };
    let mut button = row()
        .key(key)
        .role("button")
        .label(label)
        .h(32.0)
        .px(14.0)
        .center_y()
        .radius(t.radius_button)
        .fill(fill)
        .hover(hover)
        .press(press)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_press(s, tx)
        }))
        .child(ui_text(label, t, 12.5, 600.0, text_color).a11y_hidden());
    if autofocus {
        button = button.autofocus();
    }
    focus_border(button, t, focused, None)
}

/// Modal page dialogs (alert/confirm/prompt). Returns `None` when none is open.
pub(crate) fn overlay(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    let dialog = s.dialogs.current_dialog()?;
    let (role, title) = match dialog.kind {
        DialogKind::Alert => ("alertdialog", "Alert"),
        DialogKind::Confirm => ("dialog", "Confirm"),
        DialogKind::Prompt => ("dialog", "Prompt"),
        DialogKind::BeforeUnload => ("alertdialog", "Leave this page?"),
    };
    let host = s
        .tab_for_view(dialog.view_id)
        .and_then(|tab_id| s.browser.tab(tab_id))
        .map(|tab| host_of_url(&tab.url))
        .filter(|host| !host.is_empty())
        .map(|host| crate::state::sanitize_and_format_site(&host));
    let visible_site = host.clone().unwrap_or_else(|| "This page".to_string());
    let accessible_label = match host {
        Some(host) => format!("{title} from {host}"),
        None => title.to_string(),
    };
    let ok_focused = s.focused_key.as_deref() == Some("dialog-ok");
    let cancel_focused = s.focused_key.as_deref() == Some("dialog-cancel");
    let input_focused = s.focused_key.as_deref() == Some("dialog-input");

    let mut card = col()
        .key("dialog-card")
        .role(role)
        .label(accessible_label)
        .modal_tx(
            false,
            crate::shell::on(|s: &mut State, tx: &mut Tx| s.dismiss_current_dialog(tx)),
        )
        .w(420.0)
        .padding(20.0)
        .gap(12.0)
        .radius(t.radius_card)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .shadow(
            12.0,
            32.0,
            Color::BLACK.alpha(if t.dark { 0.5 } else { 0.18 }),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    ui_text("PAGE DIALOG", t, 10.5, 650.0, t.text_muted)
                        .grow(1.0)
                        .a11y_hidden(),
                )
                .child(
                    ui_text(visible_site, t, 11.5, 600.0, t.text_secondary)
                        .key("dialog-site")
                        .truncate()
                        .a11y_hidden(),
                ),
        )
        .child(
            ui_text(title, t, 16.0, 650.0, t.text)
                .key("dialog-title")
                .role("heading")
                .a11y_hidden(),
        );

    if !dialog.message.trim().is_empty() {
        card = card.child(
            text(dialog.message.clone())
                .key("dialog-message")
                .font(ui_font(t, 13.0, 400.0))
                .color(t.text_secondary)
                .wrap()
                .max_w(380.0),
        );
    }

    if dialog.kind == DialogKind::Prompt {
        let input = text_input(&dialog.input, input_font(t, 13.0, 400.0).lh(22.0))
            .key("dialog-input")
            .role("textbox")
            .label("Response")
            .single_line()
            .autofocus()
            .w_full()
            .h(34.0)
            .px(10.0)
            .radius(t.radius_button)
            .fill(t.address_bg)
            .color(t.address_text)
            .on_edit(crate::shell::edit(|s: &mut State| {
                s.current_dialog_input_mut()
            }))
            .on_input_key(crate::shell::on_key(
                |s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                    Key::Escape => {
                        s.dismiss_current_dialog(tx);
                        true
                    }
                    _ => false,
                },
            ))
            .on_submit(crate::shell::on(|s: &mut State, tx: &mut Tx| {
                s.accept_current_dialog(tx)
            }));
        card = card.child(focus_border(
            input,
            t,
            input_focused,
            Some(t.address_border),
        ));
    }

    let primary_autofocus = dialog.kind != DialogKind::Prompt;
    let mut actions = row().w_full().gap(8.0).justify_end().items_center();
    if dialog.kind != DialogKind::Alert {
        actions = actions.child(dialog_button(
            t,
            "dialog-cancel",
            "Cancel",
            false,
            cancel_focused,
            false,
            |s, tx| s.cancel_current_dialog(tx),
        ));
    }
    actions = actions.child(dialog_button(
        t,
        "dialog-ok",
        "OK",
        true,
        ok_focused,
        primary_autofocus,
        |s, tx| s.accept_current_dialog(tx),
    ));
    card = card.child(actions);

    Some(
        el().key("dialog-scrim")
            .role("presentation")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .fill(Color::BLACK.alpha(if t.dark { 0.5 } else { 0.35 }))
            .child(card),
    )
}
