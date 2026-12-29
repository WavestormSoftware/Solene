//! Everyday basics UI: error, certificate and crash pages, dialog overlay and popups.

use rune::{Align, Color, Cx, El, Key, KeyEvent, Tx, col, el, icon, row, text, text_input};
use solene_core::{Density, TabState};
use solene_engine::DialogKind;

use crate::icons::{REFRESH_CW, SERVER_CRASH, SHIELD, TRIANGLE_ALERT};
use crate::shell::Shell;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, input_font, primary_button, ui_font, ui_text};

fn page_shell(key: &'static str) -> El {
    col()
        .key(key)
        .w_full()
        .h_full()
        .min_h(0.0)
        .center()
        .padding(24.0)
}

fn host_or_url(tab: &TabState) -> String {
    let host = host_of_url(&tab.url);
    if host.is_empty() {
        if tab.url.trim().is_empty() {
            "New Tab".to_string()
        } else {
            tab.url.clone()
        }
    } else {
        host
    }
}

/// Whether a load failure message describes a certificate or secure-connection
/// problem rather than an ordinary network failure.
pub(crate) fn is_security_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    const PHRASES: &[&str] = &[
        "connect securely",
        "secure connection",
        "certificate",
        "self-signed",
        "self signed",
        "ssl handshake",
        "ssl verification",
        "ssl error",
        "tls handshake",
        "tls verification",
        "tls error",
    ];
    if PHRASES.iter().any(|needle| lower.contains(needle)) {
        return true;
    }
    // Ladybird's ordinary network error title is "Can’t reach <host>", even when
    // the host name happens to contain "ssl" or "tls".
    if lower.contains("can’t reach") || lower.contains("can't reach") {
        return false;
    }
    lower
        .split(|ch: char| !ch.is_ascii_alphanumeric())
        .any(|word| matches!(word, "ssl" | "tls"))
}

pub(crate) fn error_page(s: &State, t: &ThemeTokens, tab: &TabState, message: &str) -> El {
    let host = host_or_url(tab);
    let retry_focused = s.focused_key.as_deref() == Some("page-retry");
    let compact = s.config.appearance.density == Density::Compact;
    let icon_size = if compact { 32.0 } else { 42.0 };
    let security = is_security_error(message);
    let heading = if security {
        "This site can't provide a secure connection"
    } else {
        "This page couldn't be loaded"
    };
    let glyph = if security { &SHIELD } else { &TRIANGLE_ALERT };
    let detail = if message.trim().is_empty() {
        if security {
            "The site's certificate could not be verified."
        } else {
            "The page could not be loaded."
        }
    } else {
        message
    };
    page_shell("error-page")
        .gap(10.0)
        .child(icon(glyph, icon_size).color(t.danger).a11y_hidden())
        .child(
            ui_text(heading, t, 20.0, 650.0, t.text)
                .key("error-heading")
                .align(Align::Center)
                .role("heading"),
        )
        .child(ui_text(host, t, 12.5, 500.0, t.text_secondary).align(Align::Center))
        .child(
            text(detail.to_string())
                .key("error-detail")
                .font(ui_font(t, 13.0, 400.0))
                .color(t.text_secondary)
                .wrap()
                .max_w(460.0)
                .align(Align::Center),
        )
        .child(el().mt(6.0).child(primary_button(
            "page-retry",
            "Try again",
            Some(&REFRESH_CW),
            t,
            retry_focused,
            |s: &mut State, _tx: &mut Tx| s.retry_active_tab(),
        )))
}

pub(crate) fn crash_page(s: &State, t: &ThemeTokens, tab: &TabState, message: &str) -> El {
    let title = if tab.title.trim().is_empty() {
        host_or_url(tab)
    } else {
        tab.title.clone()
    };
    let reload_focused = s.focused_key.as_deref() == Some("page-reload");
    let compact = s.config.appearance.density == Density::Compact;
    let icon_size = if compact { 32.0 } else { 42.0 };
    let detail = if message.trim().is_empty() {
        "The page stopped responding."
    } else {
        message
    };
    page_shell("crash-page")
        .gap(10.0)
        .child(icon(&SERVER_CRASH, icon_size).color(t.danger).a11y_hidden())
        .child(
            ui_text("This tab crashed", t, 20.0, 650.0, t.text)
                .key("crash-heading")
                .align(Align::Center)
                .role("heading"),
        )
        .child(ui_text(title, t, 12.5, 500.0, t.text_secondary).align(Align::Center))
        .child(
            text(detail.to_string())
                .key("crash-detail")
                .font(ui_font(t, 13.0, 400.0))
                .color(t.text_secondary)
                .wrap()
                .max_w(460.0)
                .align(Align::Center),
        )
        .child(el().mt(6.0).child(primary_button(
            "page-reload",
            "Reload page",
            Some(&REFRESH_CW),
            t,
            reload_focused,
            |s: &mut State, _tx: &mut Tx| s.retry_active_tab(),
        )))
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;
    use rune::{Env, Runtime};
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };

    struct NullEngine;

    impl Engine for NullEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, _command: EngineCommand) -> Result<(), EngineError> {
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    fn runtime(state: State) -> Runtime<Shell> {
        Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        )
    }

    #[test]
    fn security_error_messages_are_detected() {
        assert!(is_security_error(
            "Can’t connect securely to self-signed.example"
        ));
        assert!(is_security_error("The server's certificate has expired"));
        assert!(is_security_error("SSL handshake failed"));
        assert!(is_security_error("TLS negotiation failed"));
        assert!(!is_security_error("Can’t reach offline.example"));
        assert!(!is_security_error("Can’t reach ssl.example"));
        assert!(!is_security_error("Timeout reached"));
    }

    #[test]
    fn certificate_error_page_uses_security_heading() {
        let mut state = State::for_test(Box::new(NullEngine));
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_url(tab, "https://self-signed.example/");
        state.browser.set_title(tab, "self-signed.example");
        state
            .browser
            .fail_load(tab, "Can’t connect securely to self-signed.example");
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("error-page").is_some());
        assert!(rt.find("error-heading").is_some());
        assert!(rt.find("page-retry").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("error-heading")
                && node
                    .label()
                    .is_some_and(|label| label.contains("secure connection"))
        }));
    }

    #[test]
    fn crash_page_keeps_reload_button() {
        let mut state = State::for_test(Box::new(NullEngine));
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_url(tab, "https://example.com/");
        state.browser.set_title(tab, "Example Domain");
        state.browser.crash(tab, "renderer gone");
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("crash-page").is_some());
        assert!(rt.find("page-reload").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("page-reload")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Reload page"))
        }));
    }
}
