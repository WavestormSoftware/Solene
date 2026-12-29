//! Vertical tab sidebar (expanded list and collapsed icon rail).

use rune::{
    Color, Cursor, Cx, Drag, El, Key, KeyEvent, Orientation, Phase, ScrollSpec, Tx, col, el, icon,
    row, text,
};
use solene_core::{Density, SidebarSide, TabState};

use crate::icons::{PIN, PIN_OFF, PLUS, X};
use crate::shell::Shell;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{
    IconButtonSpec, action_button, focus_border, letter_badge, sp, tab_initial, ui_font, ui_label,
    ui_text,
};

fn row_height(density: Density) -> f32 {
    match density {
        Density::Compact => 28.0,
        Density::Normal => 32.0,
        Density::Roomy => 36.0,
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

pub(crate) fn sidebar(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> El {
    let width = s.effective_sidebar_width();
    let collapsed = s.config.layout.collapsed;
    let side = s.config.layout.sidebar_side;
    let borders = match side {
        SidebarSide::Left => [0.0, 1.0, 0.0, 0.0],
        SidebarSide::Right => [0.0, 0.0, 0.0, 1.0],
    };
    let inner = if collapsed {
        collapsed_sidebar(s, t)
    } else {
        expanded_sidebar(s, t)
    };
    let grip_x = match side {
        SidebarSide::Left => width - 5.0,
        SidebarSide::Right => 0.0,
    };
    let grip = sidebar_grip(s, t, side).absolute(grip_x, 0.0);
    el().key("sidebar-wrap")
        .w(width)
        .h_full()
        .fill(t.sidebar_bg)
        .border_sides(borders, t.sidebar_border)
        .child(inner)
        .child(grip)
}

fn expanded_sidebar(s: &State, t: &ThemeTokens) -> El {
    let row_h = row_height(s.config.appearance.density) * t.spacing;
    let has_pinned = s.browser.tabs.iter().any(|tab| tab.pinned);
    let mut list = col()
        .key("tab-list")
        .role("tablist")
        .label("Tabs")
        .orientation(Orientation::Vertical)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .px(sp(t, 6.0))
        .py(sp(t, 4.0))
        .gap(sp(t, 1.0))
        .scroll(ScrollSpec::default());

    let pinned: Vec<&TabState> = s.browser.tabs.iter().filter(|tab| tab.pinned).collect();
    let unpinned: Vec<&TabState> = s.browser.tabs.iter().filter(|tab| !tab.pinned).collect();

    if pinned.is_empty() && unpinned.is_empty() {
        list = list.child(
            ui_text("No tabs", t, 12.0, 450.0, t.tab_text_muted)
                .px(8.0)
                .py(8.0)
                .a11y_hidden(),
        );
    }
    for tab in &pinned {
        list = list.child(tab_row(s, t, tab, row_h));
    }
    if has_pinned {
        list = list.child(
            row()
                .key("pinned-divider")
                .w_full()
                .h(9.0)
                .center_y()
                .px(2.0)
                .child(el().w_full().h(1.0).fill(t.divider).a11y_hidden()),
        );
    }
    for tab in &unpinned {
        list = list.child(tab_row(s, t, tab, row_h));
    }
    list = list.child(
        col()
            .key("sidebar-new-tab")
            .w_full()
            .pt(2.0)
            .child(new_tab_row(s, t, row_h)),
    );

    col()
        .key("sidebar")
        .role("navigation")
        .label("Tabs")
        .w_full()
        .h_full()
        .fill(t.sidebar_bg)
        .child(list)
}

fn collapsed_sidebar(s: &State, t: &ThemeTokens) -> El {
    let has_pinned = s.browser.tabs.iter().any(|tab| tab.pinned);
    let mut list = col()
        .key("tab-list")
        .role("tablist")
        .label("Tabs")
        .orientation(Orientation::Vertical)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .items_center()
        .py(sp(t, 8.0))
        .gap(sp(t, 1.0))
        .scroll(ScrollSpec::default());

    let pinned: Vec<&TabState> = s.browser.tabs.iter().filter(|tab| tab.pinned).collect();
    let unpinned: Vec<&TabState> = s.browser.tabs.iter().filter(|tab| !tab.pinned).collect();
    for tab in &pinned {
        list = list.child(collapsed_tab(s, t, tab));
    }
    if has_pinned {
        list = list.child(
            row()
                .key("pinned-divider")
                .w(24.0)
                .h(9.0)
                .center()
                .child(el().w_full().h(1.0).fill(t.divider).a11y_hidden()),
        );
    }
    for tab in &unpinned {
        list = list.child(collapsed_tab(s, t, tab));
    }

    let plus_key = "new-tab".to_string();
    let plus_focused = s.focused_key.as_deref() == Some(plus_key.as_str());
    let plus = col()
        .key("sidebar-footer")
        .w_full()
        .pb(8.0)
        .items_center()
        .child(focus_border(
            el().key(plus_key)
                .role("button")
                .label("New Tab")
                .size(32.0, 32.0)
                .center()
                .radius(t.radius_tab)
                .fill(Color::TRANSPARENT)
                .hover(t.tab_hover_bg)
                .press(t.control_pressed)
                .focusable(true)
                .press_on_return()
                .on_press(crate::shell::on(|s: &mut State, _tx: &mut Tx| s.new_tab()))
                .child(icon(&PLUS, 16.0).color(t.tab_text_muted).a11y_hidden()),
            t,
            plus_focused,
            None,
        ));

    col()
        .key("sidebar")
        .role("navigation")
        .label("Tabs")
        .w_full()
        .h_full()
        .fill(t.sidebar_bg)
        .child(list)
        .child(plus)
}

fn tab_row(s: &State, t: &ThemeTokens, tab: &TabState, row_h: f32) -> El {
    let active = s.browser.active_tab == Some(tab.id);
    let hovered = s.hovered_tab == Some(tab.id);
    let id = tab.id;
    let pinned = tab.pinned;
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
    let show_pin = hovered;
    let show_close = active || hovered;

    let fill = if active {
        t.tab_active_bg
    } else {
        t.tab_hover_bg
    };
    let mut row_el = row()
        .key(key.clone())
        .role("tab")
        .label(title.clone())
        .description(description)
        .checked(active)
        .focusable(true)
        .h(row_h)
        .w_full()
        .px(sp(t, 8.0))
        .gap(sp(t, 8.0))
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
        )
        .child(letter_badge(&tab_initial(&title), active, t).a11y_hidden())
        .child(
            text(ui_label(title.clone(), t))
                .font(ui_font(t, 12.5, if active { 600.0 } else { 450.0 }))
                .color(t.tab_text)
                .grow(1.0)
                .min_w(0.0)
                .truncate_fade()
                .help_when_truncated(title.clone())
                .a11y_hidden(),
        );

    if show_pin {
        let pin_key = format!("pin-tab-{}", id.get());
        let pin_focused = s.focused_key.as_deref() == Some(pin_key.as_str());
        let mut spec = IconButtonSpec::new(
            pin_key,
            if pinned { "Unpin tab" } else { "Pin tab" },
            if pinned { &PIN_OFF } else { &PIN },
            pin_focused,
        )
        .size(20.0, 12.0);
        if pinned {
            spec = spec.icon_color(t.accent);
        }
        row_el = row_el.child(action_button(t, spec, move |s, _tx| {
            s.set_pinned(id, !pinned)
        }));
    } else if pinned {
        row_el = row_el.child(
            el().size(20.0, 20.0)
                .center()
                .child(icon(&PIN, 11.0).color(t.tab_text_muted).a11y_hidden()),
        );
    }
    if show_close {
        let close_key = format!("close-tab-{}", id.get());
        let close_focused = s.focused_key.as_deref() == Some(close_key.as_str());
        let spec = IconButtonSpec::new(close_key, format!("Close tab: {title}"), &X, close_focused)
            .size(20.0, 12.0);
        row_el = row_el.child(action_button(t, spec, move |s, _tx| s.close_tab(id)));
    }

    focus_border(row_el, t, focused, None)
}

fn collapsed_tab(s: &State, t: &ThemeTokens, tab: &TabState) -> El {
    let active = s.browser.active_tab == Some(tab.id);
    let id = tab.id;
    let pinned = tab.pinned;
    let key = format!("tab-{}", id.get());
    let focused = s.focused_key.as_deref() == Some(key.as_str());
    let title = tab_display_title(tab);
    let host = host_of_url(&tab.url);
    let label = if host.is_empty() {
        title.clone()
    } else {
        format!("{title} — {host}")
    };
    let description = if pinned { "Pinned tab" } else { "Tab" };
    let button = el()
        .key(key)
        .role("tab")
        .label(label)
        .description(description)
        .checked(active)
        .focusable(true)
        .size(32.0, 32.0)
        .center()
        .radius(t.radius_tab)
        .fill(if active {
            t.tab_active_bg
        } else {
            Color::TRANSPARENT
        })
        .hover(if active {
            t.tab_active_bg
        } else {
            t.tab_hover_bg
        })
        .press(t.control_pressed)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
            s.select_tab(id)
        }))
        .a11y_action(
            "pin",
            if pinned { "Unpin tab" } else { "Pin tab" },
            move |s: &mut State, _tx: &mut Tx| s.set_pinned(id, !pinned),
        )
        .child(letter_badge(&tab_initial(&title), active, t).a11y_hidden());
    focus_border(button, t, focused, None)
}

fn new_tab_row(s: &State, t: &ThemeTokens, row_h: f32) -> El {
    let key = "new-tab".to_string();
    let focused = s.focused_key.as_deref() == Some(key.as_str());
    let row_el = row()
        .key(key)
        .role("button")
        .label("New Tab")
        .h(row_h)
        .w_full()
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius_tab)
        .fill(Color::TRANSPARENT)
        .hover(t.tab_hover_bg)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(|s: &mut State, _tx: &mut Tx| s.new_tab()))
        .child(icon(&PLUS, 15.0).color(t.tab_text_muted).a11y_hidden())
        .child(
            ui_text("New Tab", t, 12.5, 450.0, t.tab_text_muted)
                .grow(1.0)
                .min_w(0.0)
                .truncate_fade()
                .a11y_hidden(),
        );
    focus_border(row_el, t, focused, None)
}

fn sidebar_grip(s: &State, t: &ThemeTokens, side: SidebarSide) -> El {
    let key = "sidebar-grip";
    let focused = s.focused_key.as_deref() == Some(key);
    let grip = el()
        .key(key)
        .role("slider")
        .orientation(Orientation::Horizontal)
        .label("Sidebar width")
        .description("Drag or press Left and Right arrows to resize the sidebar")
        .a11y_value(format!("{:.0} pixels", s.effective_sidebar_width()))
        .w(5.0)
        .h_full()
        .cursor(Cursor::ResizeEw)
        .fill(Color::TRANSPARENT)
        .hover(t.divider)
        .press(t.control_pressed)
        .focusable(true)
        .on_drag(crate::shell::on_drag(
            move |s: &mut State, drag: &mut Drag, _tx: &mut Tx| match drag.phase {
                Phase::Down => {
                    s.hold_page_size(true);
                    s.sidebar_drag_start();
                }
                Phase::Move => s.sidebar_drag_to(drag.dx),
                Phase::Up => s.hold_page_size(false),
            },
        ))
        .on_key(crate::shell::on_key(
            move |s: &mut State, ev: &KeyEvent, _tx: &mut Tx| {
                let delta = match ev.key {
                    Key::Left => {
                        if side == SidebarSide::Left {
                            -10.0
                        } else {
                            10.0
                        }
                    }
                    Key::Right => {
                        if side == SidebarSide::Left {
                            10.0
                        } else {
                            -10.0
                        }
                    }
                    _ => return false,
                };
                s.resize_sidebar_by(delta);
                true
            },
        ));
    focus_border(grip, t, focused, None)
}
