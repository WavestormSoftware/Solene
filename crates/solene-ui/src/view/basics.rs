//! Everyday basics UI: error, certificate and crash pages, dialog overlay and popups.

use rune::{Align, Cx, El, Tx, col, el, icon, text};
use solene_core::{Density, TabState};

use crate::icons::{REFRESH_CW, SERVER_CRASH, TRIANGLE_ALERT};
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{primary_button, ui_text};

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

pub(crate) fn error_page(s: &State, t: &ThemeTokens, tab: &TabState, message: &str) -> El {
    let host = host_or_url(tab);
    let retry_focused = s.focused_key.as_deref() == Some("page-retry");
    let compact = s.config.appearance.density == Density::Compact;
    let icon_size = if compact { 32.0 } else { 42.0 };
    page_shell("error-page")
        .gap(10.0)
        .child(
            icon(&TRIANGLE_ALERT, icon_size)
                .color(t.danger)
                .a11y_hidden(),
        )
        .child(
            ui_text("This page couldn't be loaded", t, 20.0, 650.0, t.text)
                .align(Align::Center)
                .role("heading"),
        )
        .child(ui_text(host, t, 12.5, 500.0, t.text_secondary).align(Align::Center))
        .child(
            text(message.to_string())
                .font(crate::view::widgets::ui_font(t, 13.0, 400.0))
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
    page_shell("crash-page")
        .gap(10.0)
        .child(icon(&SERVER_CRASH, icon_size).color(t.danger).a11y_hidden())
        .child(
            ui_text("This tab crashed", t, 20.0, 650.0, t.text)
                .align(Align::Center)
                .role("heading"),
        )
        .child(ui_text(title, t, 12.5, 500.0, t.text_secondary).align(Align::Center))
        .child(
            text(message.to_string())
                .font(crate::view::widgets::ui_font(t, 13.0, 400.0))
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

/// Modal page dialogs (alert/confirm/prompt). Returns `None` when none is open.
pub(crate) fn overlay(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<State>) -> Option<El> {
    None
}
