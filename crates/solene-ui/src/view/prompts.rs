//! Shared prompt overlay and blocked-popup notices.
//!
//! Prompts are rendered after the page and all other chrome so page content
//! can never cover or imitate them. The safe choice is focused when a modal
//! prompt opens.

use crate::icons::SHIELD;
use crate::state::{State, TOOLBAR_HEIGHT};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, ui_text};
use rune::{Color, Cx, El, Tx, col, el, icon, row};

fn prompt_button(
    key: &'static str,
    label: &str,
    primary: bool,
    focused: bool,
    autofocus: bool,
    t: &ThemeTokens,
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
        .label(label.to_string())
        .h(32.0)
        .px(14.0)
        .center_y()
        .radius(t.radius_button)
        .fill(fill)
        .hover(hover)
        .press(press)
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut State, tx: &mut Tx| on_press(s, tx))
        .child(
            ui_text(label.to_string(), t, 12.5, 600.0, text_color)
                .truncate()
                .a11y_hidden(),
        );
    if autofocus {
        button = button.autofocus();
    }
    focus_border(button, t, focused, None)
}

pub(crate) fn overlay(s: &State, t: &ThemeTokens, _cx: &mut Cx<State>) -> Option<El> {
    let prompt = s.current_prompt()?;
    let safe_focused = s.focused_key.as_deref() == Some("prompt-safe");
    let allow_focused = s.focused_key.as_deref() == Some("prompt-allow");
    let label = format!("{} for {}", prompt.title, prompt.site);

    let mut card = col()
        .key("prompt-card")
        .role("alertdialog")
        .label(label)
        .modal_tx(false, |s: &mut State, tx: &mut Tx| {
            s.dismiss_current_prompt(tx)
        })
        .w(440.0)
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
                .child(icon(&SHIELD, 16.0).color(t.accent).a11y_hidden())
                .child(
                    ui_text("SOLENE", t, 10.5, 650.0, t.text_muted)
                        .grow(1.0)
                        .a11y_hidden(),
                )
                .child(
                    ui_text(prompt.site.clone(), t, 11.5, 600.0, t.text_secondary)
                        .key("prompt-site")
                        .truncate()
                        .a11y_hidden(),
                ),
        )
        .child(
            ui_text(prompt.title.clone(), t, 16.0, 650.0, t.text)
                .key("prompt-title")
                .role("heading")
                .a11y_hidden(),
        )
        .child(
            ui_text(prompt.message.clone(), t, 13.0, 400.0, t.text_secondary)
                .key("prompt-message")
                .wrap()
                .max_w(400.0),
        );

    let mut actions = row().w_full().gap(8.0).justify_end().items_center();
    actions = actions.child(prompt_button(
        "prompt-allow",
        &prompt.allow_label,
        false,
        allow_focused,
        false,
        t,
        |s, tx| s.allow_current_prompt(tx),
    ));
    actions = actions.child(prompt_button(
        "prompt-safe",
        &prompt.safe_label,
        true,
        safe_focused,
        true,
        t,
        |s, tx| s.dismiss_current_prompt(tx),
    ));
    card = card.child(actions);

    Some(
        el().key("prompt-scrim")
            .role("presentation")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .center()
            .hit()
            .fill(Color::BLACK.alpha(if t.dark { 0.5 } else { 0.35 }))
            .child(card),
    )
}

pub(crate) fn notices(s: &State, t: &ThemeTokens, cx: &mut Cx<State>) -> Option<El> {
    let notice = s.active_popup_notice()?;
    let (win_w, _win_h) = cx.window_size();
    let tab_id = notice.tab_id;
    let safe_focused = s.focused_key.as_deref() == Some("popup-dismiss");
    let allow_focused = s.focused_key.as_deref() == Some("popup-allow-site");
    let x = (win_w - 372.0).max(8.0);
    let y = TOOLBAR_HEIGHT + 8.0;
    let label = format!("Popup blocked from {}", notice.site);
    Some(
        col()
            .key("popup-blocked-notice")
            .role("region")
            .label(label)
            .absolute(x, y)
            .w(360.0)
            .padding(12.0)
            .gap(8.0)
            .radius(t.radius_card)
            .fill(t.page_card_bg)
            .border(1.0, t.page_card_border)
            .shadow(
                8.0,
                24.0,
                Color::BLACK.alpha(if t.dark { 0.45 } else { 0.16 }),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(icon(&SHIELD, 14.0).color(t.accent).a11y_hidden())
                    .child(
                        ui_text("Popup blocked", t, 12.5, 650.0, t.text)
                            .key("popup-blocked-title")
                            .grow(1.0),
                    ),
            )
            .child(
                ui_text(
                    format!("{} tried to open a popup.", notice.site),
                    t,
                    12.0,
                    400.0,
                    t.text_secondary,
                )
                .wrap()
                .a11y_hidden(),
            )
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .justify_end()
                    .items_center()
                    .child(prompt_button(
                        "popup-dismiss",
                        &notice.safe_label,
                        false,
                        safe_focused,
                        false,
                        t,
                        move |s, _tx| {
                            s.dismiss_blocked_popup(tab_id);
                        },
                    ))
                    .child(prompt_button(
                        "popup-allow-site",
                        &notice.allow_label,
                        true,
                        allow_focused,
                        false,
                        t,
                        move |s, tx| {
                            s.allow_blocked_popup(tab_id, tx);
                        },
                    )),
            ),
    )
}
