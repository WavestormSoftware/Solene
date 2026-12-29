//! Shared prompt overlay and blocked-popup notices.
//!
//! Prompts are rendered after the page and all other chrome so page content
//! can never cover or imitate them. The safe choice is focused when a modal
//! prompt opens.

use crate::icons::SHIELD;
use crate::shell::Shell;
use crate::state::{PromptKind, State};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, input_font, ui_text};
use rune::{Color, Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text_input};

fn prompt_button(
    key: &'static str,
    label: &str,
    primary: bool,
    focused: bool,
    enabled: bool,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let fill = if !enabled {
        t.control_hover
    } else if primary {
        t.accent
    } else {
        t.control_hover
    };
    let hover = if !enabled {
        t.control_hover
    } else if primary {
        t.accent.alpha(0.9)
    } else {
        t.control_pressed
    };
    let press = if !enabled {
        t.control_hover
    } else if primary {
        t.accent.alpha(0.8)
    } else {
        t.divider
    };
    let text_color = if !enabled {
        t.text_muted
    } else if primary {
        t.accent_text
    } else {
        t.text
    };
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
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return();
    if enabled {
        button = button.on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_press(s, tx)
        }));
    }
    button = button.child(
        ui_text(label.to_string(), t, 12.5, 600.0, text_color)
            .truncate()
            .a11y_hidden(),
    );
    focus_border(button, t, focused && enabled, None)
}

fn input_style(t: &ThemeTokens) -> rune::TextStyle {
    input_font(t, 13.0, 400.0).lh(22.0)
}

pub(crate) fn overlay(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    let prompt = s.current_prompt()?;
    let safe_focused = s.focused_key.as_deref() == Some("prompt-safe");
    let allow_focused = s.focused_key.as_deref() == Some("prompt-allow");
    let extra_focused = s.focused_key.as_deref() == Some("prompt-extra");
    let label = format!("{} for {}", prompt.title, prompt.site);

    let mut card = col()
        .key("prompt-card")
        .role("alertdialog")
        .label(label)
        .modal_tx(
            false,
            crate::shell::on(|s: &mut State, tx: &mut Tx| s.cancel_current_prompt(tx)),
        )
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

    match &prompt.kind {
        PromptKind::Authentication { .. } => {
            let username_focused = s.focused_key.as_deref() == Some("prompt-username");
            let password_focused = s.focused_key.as_deref() == Some("prompt-password");
            if let Some(username) = s.current_auth_username() {
                let input = text_input(username, input_style(t))
                    .key("prompt-username")
                    .role("textbox")
                    .label("Username")
                    .single_line()
                    .w_full()
                    .h(34.0)
                    .px(10.0)
                    .radius(t.radius_button)
                    .fill(t.address_bg)
                    .color(t.address_text)
                    .on_edit_opt(crate::shell::edit_opt(|s: &mut State| {
                        s.current_auth_username_mut()
                    }))
                    .on_input_key(crate::shell::on_key(
                        |s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                            Key::Escape => {
                                s.cancel_current_prompt(tx);
                                true
                            }
                            _ => false,
                        },
                    ))
                    .on_submit(crate::shell::on(|s: &mut State, tx: &mut Tx| {
                        s.submit_authentication_prompt(tx)
                    }));
                card = card.child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .child(ui_text("Username", t, 11.5, 500.0, t.text_secondary).a11y_hidden())
                        .child(focus_border(
                            input,
                            t,
                            username_focused,
                            Some(t.address_border),
                        )),
                );
            }
            if let Some(password) = s.current_auth_password() {
                let input = text_input(password, input_style(t))
                    .key("prompt-password")
                    .role("textbox")
                    .label("Password")
                    .secure()
                    .single_line()
                    .w_full()
                    .h(34.0)
                    .px(10.0)
                    .radius(t.radius_button)
                    .fill(t.address_bg)
                    .color(t.address_text)
                    .on_edit_opt(crate::shell::edit_opt(|s: &mut State| {
                        s.current_auth_password_mut()
                    }))
                    .on_input_key(crate::shell::on_key(
                        |s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                            Key::Escape => {
                                s.cancel_current_prompt(tx);
                                true
                            }
                            _ => false,
                        },
                    ))
                    .on_submit(crate::shell::on(|s: &mut State, tx: &mut Tx| {
                        s.submit_authentication_prompt(tx)
                    }));
                card = card.child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .child(ui_text("Password", t, 11.5, 500.0, t.text_secondary).a11y_hidden())
                        .child(focus_border(
                            input,
                            t,
                            password_focused,
                            Some(t.address_border),
                        )),
                );
            }
        }
        PromptKind::DownloadPath { .. } => {
            let path_focused = s.focused_key.as_deref() == Some("prompt-path-input");
            if let Some(input_state) = s.current_download_path_input() {
                let input = text_input(input_state, input_style(t))
                    .key("prompt-path-input")
                    .role("textbox")
                    .label("Save as")
                    .single_line()
                    .w_full()
                    .h(34.0)
                    .px(10.0)
                    .radius(t.radius_button)
                    .fill(t.address_bg)
                    .color(t.address_text)
                    .on_edit_opt(crate::shell::edit_opt(|s: &mut State| {
                        s.current_download_path_input_mut()
                    }))
                    .on_input_change(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
                        s.clear_current_download_path_error();
                    }))
                    .on_input_key(crate::shell::on_key(
                        |s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                            Key::Escape => {
                                s.cancel_current_prompt(tx);
                                true
                            }
                            _ => false,
                        },
                    ))
                    .on_submit(crate::shell::on(|s: &mut State, tx: &mut Tx| {
                        s.allow_current_prompt(tx)
                    }));
                card = card.child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .child(ui_text("Save as", t, 11.5, 500.0, t.text_secondary).a11y_hidden())
                        .child(focus_border(input, t, path_focused, Some(t.address_border))),
                );
            }
            if let Some(error) = s.current_download_path_error() {
                card = card.child(
                    ui_text(error.to_string(), t, 12.0, 500.0, t.danger)
                        .key("prompt-path-error")
                        .role("alert")
                        .wrap()
                        .max_w(400.0),
                );
            }
        }
        PromptKind::FilePicker {
            allow_multiple,
            accepted_types,
            ..
        } => {
            let accepted = if accepted_types.trim().is_empty() {
                "Accepted types: any".to_string()
            } else {
                format!("Accepted types: {}", accepted_types.trim())
            };
            card = card.child(
                ui_text(accepted.clone(), t, 11.5, 400.0, t.text_muted)
                    .key("picker-accepted")
                    .role("status")
                    .label(accepted)
                    .truncate(),
            );
            if let Some(picker) = s.current_file_picker() {
                let up_focused = s.focused_key.as_deref() == Some("picker-up");
                let can_go_up = picker.dir.parent().is_some();
                card = card.child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(prompt_button(
                            "picker-up",
                            "Up",
                            false,
                            up_focused,
                            can_go_up,
                            t,
                            |s, _tx| {
                                s.file_picker_go_up();
                            },
                        ))
                        .child(
                            ui_text(
                                picker.dir.display().to_string(),
                                t,
                                11.5,
                                500.0,
                                t.text_secondary,
                            )
                            .key("picker-dir")
                            .role("status")
                            .label(format!("Current folder: {}", picker.dir.display()))
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                        ),
                );
                if let Some(error) = &picker.error {
                    card = card.child(
                        ui_text(error.clone(), t, 12.0, 500.0, t.danger)
                            .key("picker-error")
                            .role("alert")
                            .label(error.clone())
                            .wrap()
                            .max_w(400.0),
                    );
                }
                let mut list = col()
                    .key("picker-list")
                    .role("listbox")
                    .label("Files")
                    .w_full()
                    .max_h(220.0)
                    .gap(2.0)
                    .scroll(ScrollSpec::default());
                if picker.entries.is_empty() {
                    list = list.child(
                        ui_text("This folder is empty", t, 12.0, 400.0, t.text_muted)
                            .key("picker-empty")
                            .px(6.0)
                            .py(6.0),
                    );
                }
                for (index, entry) in picker.entries.iter().enumerate() {
                    let key = format!("picker-entry-{index}");
                    let focused = s.focused_key.as_deref() == Some(key.as_str());
                    let path = entry.path.clone();
                    if entry.is_dir {
                        let item = row()
                            .key(key)
                            .role("button")
                            .label(format!("Open folder {}", entry.name))
                            .h(28.0)
                            .w_full()
                            .px(6.0)
                            .gap(6.0)
                            .center_y()
                            .radius(t.radius_button)
                            .fill(Color::TRANSPARENT)
                            .hover(t.control_hover)
                            .press(t.control_pressed)
                            .focusable(true)
                            .press_on_return()
                            .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
                                s.file_picker_navigate_to(&path);
                            }))
                            .child(
                                ui_text("›", t, 15.0, 600.0, t.text_muted)
                                    .w(14.0)
                                    .a11y_hidden(),
                            )
                            .child(
                                ui_text(format!("{} /", entry.name), t, 12.0, 500.0, t.text)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .truncate()
                                    .a11y_hidden(),
                            );
                        list = list.child(focus_border(item, t, focused, None));
                    } else {
                        let path_key = entry.path.to_str().map(str::to_string).unwrap_or_default();
                        let selected = picker.selected.iter().any(|item| item == &path_key);
                        let fill = if selected {
                            t.accent_soft
                        } else {
                            Color::TRANSPARENT
                        };
                        let marker = el()
                            .size(14.0, 14.0)
                            .center()
                            .radius(if t.square { 0.0 } else { 3.0 })
                            .fill(if selected { t.accent } else { t.control_hover })
                            .border(
                                1.0,
                                if selected {
                                    t.accent
                                } else {
                                    t.page_card_border
                                },
                            )
                            .a11y_hidden();
                        let item = row()
                            .key(key)
                            .role(if *allow_multiple {
                                "checkbox"
                            } else {
                                "option"
                            })
                            .label(entry.name.clone())
                            .checked(selected)
                            .h(28.0)
                            .w_full()
                            .px(6.0)
                            .gap(8.0)
                            .center_y()
                            .radius(t.radius_button)
                            .fill(fill)
                            .hover(t.control_hover)
                            .press(t.control_pressed)
                            .focusable(true)
                            .press_on_return()
                            .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
                                s.file_picker_select(&path);
                            }))
                            .child(marker)
                            .child(
                                ui_text(entry.name.clone(), t, 12.0, 500.0, t.text)
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .truncate()
                                    .a11y_hidden(),
                            );
                        list = list.child(focus_border(item, t, focused, None));
                    }
                }
                card = card.child(list);
            }
        }
        PromptKind::ClipboardRead { .. }
        | PromptKind::BlockedPopup { .. }
        | PromptKind::Permission { .. }
        | PromptKind::OpenDownload { .. } => {}
    }

    let allow_visible = !prompt.allow_label.is_empty();
    let allow_enabled = match &prompt.kind {
        PromptKind::FilePicker { .. } => s
            .current_file_picker()
            .is_some_and(|picker| !picker.selected.is_empty()),
        _ => true,
    };
    let mut actions = row().w_full().gap(8.0).justify_end().items_center();
    if let Some(extra_label) = &prompt.extra_label {
        actions = actions.child(prompt_button(
            "prompt-extra",
            extra_label,
            false,
            extra_focused,
            true,
            t,
            |s, tx| s.allow_always_current_prompt(tx),
        ));
    }
    if allow_visible {
        actions = actions.child(prompt_button(
            "prompt-allow",
            &prompt.allow_label,
            false,
            allow_focused,
            allow_enabled,
            t,
            |s, tx| s.allow_current_prompt(tx),
        ));
    }
    actions = actions.child(
        prompt_button(
            "prompt-safe",
            &prompt.safe_label,
            true,
            safe_focused,
            true,
            t,
            |s, tx| s.dismiss_current_prompt(tx),
        )
        .autofocus(),
    );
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

pub(crate) fn notices(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> Option<El> {
    let notice = s.active_popup_notice()?;
    let (win_w, _win_h) = cx.window_size();
    let tab_id = notice.tab_id;
    let safe_focused = s.focused_key.as_deref() == Some("popup-dismiss");
    let allow_focused = s.focused_key.as_deref() == Some("popup-allow-site");
    let x = (win_w - 372.0).max(8.0);
    let y = crate::parts::toolbar::height(s) + 8.0;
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
                        true,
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
                        true,
                        t,
                        move |s, tx| {
                            s.allow_blocked_popup(tab_id, tx);
                        },
                    )),
            ),
    )
}
