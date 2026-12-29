//! Horizontal tab strip used when `[layout] tabs = "horizontal"`.

use rune::{Color, Cx, El, Orientation, Tx, el, icon, row, text};
use solene_core::{Density, TabState};

use crate::icons::{PIN, PIN_OFF, PLUS, X};
use crate::shell::Shell;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{
    IconButtonSpec, action_button, focus_border, letter_badge, tab_initial, ui_font, ui_label,
};

pub(crate) const TAB_BAR_HEIGHT: f32 = 36.0;

fn tab_height(density: Density) -> f32 {
    match density {
        Density::Compact => 28.0,
        Density::Normal => 30.0,
        Density::Roomy => 32.0,
    }
}

fn tab_display_title(tab: &TabState) -> String {
    if tab.title.trim().is_empty() {
        let host = host_of_url(&tab.url);
        if host.is_empty() {
            "New Tab".to_string()
        } else {
            host
        }
    } else {
        tab.title.clone()
    }
}

pub(crate) fn tab_bar(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> El {
    let tab_h = tab_height(s.config.appearance.density);
    let pinned: Vec<&TabState> = s.browser.tabs.iter().filter(|tab| tab.pinned).collect();
    let unpinned: Vec<&TabState> = s.browser.tabs.iter().filter(|tab| !tab.pinned).collect();

    let mut strip = row()
        .key("tab-bar-list")
        .role("tablist")
        .label("Tabs")
        .orientation(Orientation::Horizontal)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .center_y()
        .gap(2.0)
        .scroll_x();

    for tab in &pinned {
        strip = strip.child(horizontal_tab(s, t, tab, tab_h, true));
    }
    if !pinned.is_empty() && !unpinned.is_empty() {
        strip = strip.child(
            el().key("pinned-divider")
                .w(1.0)
                .h(18.0)
                .ml(3.0)
                .mr(3.0)
                .fill(t.divider)
                .a11y_hidden(),
        );
    }
    for tab in &unpinned {
        strip = strip.child(horizontal_tab(s, t, tab, tab_h, false));
    }

    let new_key = "new-tab".to_string();
    let new_focused = s.focused_key.as_deref() == Some(new_key.as_str());
    let new_button = focus_border(
        el().key(new_key)
            .role("button")
            .label("New Tab")
            .size(28.0, 28.0)
            .center()
            .radius(t.radius_tab)
            .fill(Color::TRANSPARENT)
            .hover(t.tab_hover_bg)
            .press(t.control_pressed)
            .focusable(true)
            .press_on_return()
            .on_press(crate::shell::on(|s: &mut State, _tx: &mut Tx| s.new_tab()))
            .child(icon(&PLUS, 14.0).color(t.tab_text_muted).a11y_hidden()),
        t,
        new_focused,
        None,
    );

    row()
        .key("tab-bar")
        .role("toolbar")
        .label("Tab strip")
        .w_full()
        .h(TAB_BAR_HEIGHT)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.sidebar_border)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .child(strip)
        .child(new_button)
}

fn horizontal_tab(s: &State, t: &ThemeTokens, tab: &TabState, tab_h: f32, pinned: bool) -> El {
    let active = s.browser.active_tab == Some(tab.id);
    let hovered = s.hovered_tab == Some(tab.id);
    let id = tab.id;
    let key = format!("tab-{}", id.get());
    let focused = s.focused_key.as_deref() == Some(key.as_str());
    let title = tab_display_title(tab);
    let host = host_of_url(&tab.url);
    let description = if host.is_empty() {
        if pinned {
            "Pinned tab".to_string()
        } else {
            "Tab".to_string()
        }
    } else {
        format!("{host}{}", if pinned { " · Pinned tab" } else { " · Tab" })
    };

    // Pinned tabs keep unpin/close controls; fixed-width tabs do not shrink.
    let width = if pinned { 84.0 } else { 188.0 };
    let fill = if active {
        t.tab_active_bg
    } else {
        t.tab_hover_bg
    };
    let mut tab_el = row()
        .key(key.clone())
        .role("tab")
        .label(title.clone())
        .description(description)
        .checked(active)
        .focusable(true)
        .h(tab_h)
        .w(width)
        .min_w(width)
        .shrink_by(0.0)
        .px(if pinned { 6.0 } else { 8.0 })
        .gap(6.0)
        .center_y()
        .radius(t.radius_tab)
        .fill(if active { fill } else { Color::TRANSPARENT })
        .hover(if active { fill } else { t.tab_hover_bg })
        .press(t.control_pressed)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
            s.select_tab(id)
        }))
        .on_hover_change(crate::shell::on1(
            move |s: &mut State, inside: bool, _tx: &mut Tx| {
                if inside {
                    if s.hovered_tab != Some(id) {
                        s.hovered_tab = Some(id);
                    }
                } else if s.hovered_tab == Some(id) {
                    s.hovered_tab = None;
                }
            },
        ))
        .a11y_action(
            "pin",
            if pinned { "Unpin tab" } else { "Pin tab" },
            move |s: &mut State, _tx: &mut Tx| s.set_pinned(id, !pinned),
        );

    tab_el = tab_el.child(letter_badge(&tab_initial(&title), active, t).a11y_hidden());
    if !pinned {
        tab_el = tab_el.child(
            text(ui_label(title.clone(), t))
                .font(ui_font(t, 12.5, if active { 600.0 } else { 450.0 }))
                .color(t.tab_text)
                .grow(1.0)
                .min_w(0.0)
                .truncate_fade()
                .help_when_truncated(title.clone())
                .a11y_hidden(),
        );
    }

    if pinned || hovered {
        let pin_key = format!("pin-tab-{}", id.get());
        let pin_focused = s.focused_key.as_deref() == Some(pin_key.as_str());
        let spec = IconButtonSpec::new(
            pin_key,
            if pinned { "Unpin tab" } else { "Pin tab" },
            if pinned { &PIN_OFF } else { &PIN },
            pin_focused,
        )
        .size(20.0, 12.0);
        if pinned {
            tab_el = tab_el.child(action_button(t, spec, move |s, _tx| {
                s.set_pinned(id, false)
            }));
        } else {
            tab_el = tab_el.child(action_button(t, spec, move |s, _tx| s.set_pinned(id, true)));
        }
    }
    if pinned || active || hovered {
        let close_key = format!("close-tab-{}", id.get());
        let close_focused = s.focused_key.as_deref() == Some(close_key.as_str());
        let spec = IconButtonSpec::new(close_key, format!("Close tab: {title}"), &X, close_focused)
            .size(20.0, 12.0);
        tab_el = tab_el.child(action_button(t, spec, move |s, _tx| s.close_tab(id)));
    }
    focus_border(tab_el, t, focused, None)
}
