//! Toolbar: history and sidebar controls, centred address bar, menus and window buttons.

use rune::{
    Align, AutoComplete, Color, Cx, El, HasPopup, Key, KeyEvent, Side, Tx, col, el, icon, row,
    text, text_input,
};
use solene_core::AddressBarLayout;

use crate::icons::{
    ARROW_LEFT, ARROW_RIGHT, CLOCK, COPY, ELLIPSIS, GLOBE, LOCK, MINUS, PANEL_LEFT, PUZZLE,
    ROTATE_CW, SEARCH, SHIELD, SQUARE, STAR, USER, X,
};
use crate::shell::Shell;
use crate::state::{MenuKind, State, TOOLBAR_HEIGHT};
use crate::theme::ThemeTokens;
use crate::view::widgets::{
    ADDRESS_HEIGHT, CONTROL_SIZE, IconButtonSpec, action_button, focus_border, input_font,
    radius_for, ui_font, ui_label, ui_text,
};

pub(crate) struct ToolbarMetrics {
    pub address_w: f32,
    pub side_slot: f32,
    pub pad_l: f32,
    pub pad_r: f32,
}

fn recognized_toolbar_item(name: &str) -> bool {
    matches!(
        name,
        "sidebar" | "back" | "forward" | "reload" | "extensions" | "profile" | "menu" | "newtab"
    )
}

fn group_width(count: usize) -> f32 {
    if count == 0 {
        0.0
    } else {
        count as f32 * CONTROL_SIZE + (count.saturating_sub(1)) as f32 * 2.0
    }
}

pub(crate) fn toolbar_metrics(
    s: &State,
    _t: &ThemeTokens,
    cx: &mut Cx<Shell>,
    win_w: f32,
) -> ToolbarMetrics {
    let insets = cx.chrome_insets();
    let pad_l = insets.leading.max(6.0);
    let pad_r = insets.trailing.max(6.0);
    let left_count = s
        .config
        .toolbar
        .left
        .iter()
        .filter(|name| recognized_toolbar_item(name))
        .count();
    let right_config = s
        .config
        .toolbar
        .right
        .iter()
        .filter(|name| recognized_toolbar_item(name))
        .count();
    let window_buttons = if cx.is_full_screen() { 0 } else { 3 };
    let zoom_extra = if s.active_zoom_percent().is_some() {
        46.0
    } else {
        0.0
    };
    let private_extra = if s.private_window { 88.0 } else { 0.0 };
    let right_count = right_config + s.extensions.toolbar.len() + window_buttons;
    let side_slot =
        group_width(left_count).max(group_width(right_count) + zoom_extra + private_extra);
    let available = (win_w - pad_l - pad_r - 2.0 * side_slot - 16.0).max(120.0);
    let address_w = match s.config.toolbar.address_bar {
        AddressBarLayout::Centered => (win_w * 0.5).min(available).max(120.0),
        AddressBarLayout::Fill => available.max(120.0),
    };
    ToolbarMetrics {
        address_w,
        side_slot,
        pad_l,
        pad_r,
    }
}

pub(crate) fn toolbar(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, win_w: f32) -> El {
    let metrics = toolbar_metrics(s, t, cx, win_w);
    let mut left_buttons = Vec::new();
    for name in &s.config.toolbar.left {
        if let Some(button) = toolbar_item_button(s, t, name) {
            left_buttons.push(button);
        }
    }

    let mut right_buttons = Vec::new();
    if s.private_window {
        right_buttons.push(private_badge(t));
    }
    if let Some(percent) = s.active_zoom_percent() {
        right_buttons.push(zoom_indicator(s, t, percent));
    }
    for (index, item) in s.extensions.toolbar.iter().enumerate() {
        let key = format!("tb-ext-action-{index}");
        let focused = s.focused_key.as_deref() == Some(key.as_str());
        let enabled = item.action.enabled;
        let title = item.title();
        let badge = item.action.badge_text.trim();
        let label = if badge.is_empty() {
            format!("Extension: {title}")
        } else {
            format!("Extension: {title} ({badge})")
        };
        let description = if item.name.trim().is_empty() {
            "Extension action".to_string()
        } else {
            format!("{} extension action", item.name.trim())
        };
        let (badge_bg, badge_fg) = crate::view::extensions::badge_colors(&item.action, t);
        let mut button = el()
            .key(key.clone())
            .role("button")
            .label(label)
            .description(description)
            .size(CONTROL_SIZE, CONTROL_SIZE)
            .center()
            .radius(t.radius_button)
            .fill(Color::TRANSPARENT)
            .hover(if enabled {
                t.control_hover
            } else {
                Color::TRANSPARENT
            })
            .press(if enabled {
                t.control_pressed
            } else {
                Color::TRANSPARENT
            })
            .focusable(enabled)
            .disabled(!enabled)
            .press_on_return()
            .child(
                if let Some(px) = s.extensions.icon_pixels(&item.extension_id) {
                    el().size(16.0, 16.0)
                        .radius(radius_for(t, 3.0))
                        .pixels(px)
                        .a11y_hidden()
                } else {
                    icon(&PUZZLE, 16.0)
                        .color(if enabled {
                            t.text_secondary
                        } else {
                            t.text_muted
                        })
                        .a11y_hidden()
                },
            );
        if enabled {
            let extension_id = item.extension_id.clone();
            button = button.on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
                s.extension_click_action(&extension_id);
            }));
        }
        if !badge.is_empty() {
            button = button.child(
                row()
                    .key(format!("tb-ext-badge-{index}"))
                    .absolute(15.0, 1.0)
                    .min_w(13.0)
                    .h(14.0)
                    .px(3.0)
                    .center()
                    .radius(radius_for(t, 7.0))
                    .fill(badge_bg)
                    .child(
                        text(badge.to_string())
                            .font(ui_font(t, 9.0, 700.0))
                            .color(badge_fg)
                            .a11y_hidden(),
                    ),
            );
        }
        right_buttons.push(focus_border(button, t, focused, None));
    }
    for name in &s.config.toolbar.right {
        if let Some(button) = toolbar_item_button(s, t, name) {
            right_buttons.push(button);
        }
    }
    if !cx.is_full_screen() {
        right_buttons.push(window_minimize_button(s, t));
        right_buttons.push(window_maximize_button(s, t, cx.is_maximized()));
        right_buttons.push(window_close_button(s, t));
    }

    let address = address_bar(s, t, cx, metrics.address_w);

    row()
        .key("toolbar")
        .role("toolbar")
        .label("Browser toolbar")
        .w_full()
        .h(TOOLBAR_HEIGHT)
        .fill(t.toolbar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.divider)
        .center_y()
        .window_drag()
        .pl(metrics.pad_l)
        .pr(metrics.pad_r)
        .child(
            row()
                .key("toolbar-left")
                .no_window_drag()
                .h_full()
                .w(metrics.side_slot)
                .center_y()
                .gap(2.0)
                .children(left_buttons),
        )
        .child(el().grow(1.0))
        .child(address)
        .child(el().grow(1.0))
        .child(
            row()
                .key("toolbar-right")
                .no_window_drag()
                .h_full()
                .w(metrics.side_slot)
                .center_y()
                .justify_end()
                .gap(2.0)
                .children(right_buttons),
        )
}

fn toolbar_item_button(s: &State, t: &ThemeTokens, name: &str) -> Option<El> {
    match name {
        "sidebar" => {
            let key = "tb-sidebar";
            let focused = s.focused_key.as_deref() == Some(key);
            let collapsed = s.config.layout.collapsed;
            let label = if collapsed {
                "Show sidebar"
            } else {
                "Hide sidebar"
            };
            let mut spec = IconButtonSpec::new(key, label, &PANEL_LEFT, focused);
            if let Some(shortcut) = s.shortcut_label("sidebar.toggle") {
                spec = spec.description(format!("Toggle sidebar ({shortcut})"));
            }
            Some(action_button(t, spec, |s, tx| {
                let _ = crate::state::run_action(s, "sidebar.toggle", None, tx);
            }))
        }
        "back" => {
            let key = "tb-back";
            let focused = s.focused_key.as_deref() == Some(key);
            let enabled = s.history().0;
            let mut spec = IconButtonSpec::new(key, "Back", &ARROW_LEFT, focused).enabled(enabled);
            if let Some(shortcut) = s.shortcut_label("page.back") {
                spec = spec.description(format!("Go back ({shortcut})"));
            }
            Some(action_button(t, spec, |s, tx| {
                let _ = crate::state::run_action(s, "page.back", None, tx);
            }))
        }
        "forward" => {
            let key = "tb-forward";
            let focused = s.focused_key.as_deref() == Some(key);
            let enabled = s.history().1;
            Some(action_button(
                t,
                IconButtonSpec::new(key, "Forward", &ARROW_RIGHT, focused).enabled(enabled),
                |s, tx| {
                    let _ = crate::state::run_action(s, "page.forward", None, tx);
                },
            ))
        }
        "reload" => {
            let key = "tb-reload";
            let focused = s.focused_key.as_deref() == Some(key);
            let loading = s.active_is_loading();
            let enabled = s.can_reload();
            let label = if loading { "Stop loading" } else { "Reload" };
            let glyph = if loading { &X } else { &ROTATE_CW };
            Some(action_button(
                t,
                IconButtonSpec::new(key, label, glyph, focused).enabled(enabled),
                |s, tx| {
                    let action = if s.active_is_loading() {
                        "page.stop"
                    } else {
                        "page.reload"
                    };
                    let _ = crate::state::run_action(s, action, None, tx);
                },
            ))
        }
        "newtab" => {
            let key = "tb-newtab";
            let focused = s.focused_key.as_deref() == Some(key);
            let mut spec = IconButtonSpec::new(key, "New tab", &crate::icons::PLUS, focused);
            if let Some(shortcut) = s.shortcut_label("tab.new") {
                spec = spec.description(format!("Open a new tab ({shortcut})"));
            }
            Some(action_button(t, spec, |s, tx| {
                let _ = crate::state::run_action(s, "tab.new", None, tx);
            }))
        }
        "extensions" => Some(menu_button(
            s,
            t,
            "tb-extensions",
            "Extensions",
            &PUZZLE,
            MenuKind::Extensions,
        )),
        "profile" => Some(menu_button(
            s,
            t,
            "tb-profile",
            "Profile",
            &USER,
            MenuKind::Profile,
        )),
        "menu" => Some(menu_button(
            s,
            t,
            "tb-main-menu",
            "Main menu",
            &ELLIPSIS,
            MenuKind::Main,
        )),
        _ => None,
    }
}

fn menu_button(
    s: &State,
    t: &ThemeTokens,
    key: &'static str,
    label: &str,
    glyph: &'static rune::Icon,
    kind: MenuKind,
) -> El {
    let focused = s.focused_key.as_deref() == Some(key);
    let active = s.menu == Some(kind);
    let button = action_button(
        t,
        IconButtonSpec::new(key, label, glyph, focused).active(active),
        move |s, tx| {
            let action = match kind {
                MenuKind::Main => "menu.main",
                MenuKind::Profile => "menu.profile",
                MenuKind::Extensions => "menu.extensions",
                MenuKind::SiteControls => "menu.site",
            };
            let _ = crate::state::run_action(s, action, None, tx);
        },
    );
    button
        .has_popup(HasPopup::Menu)
        .expanded(active)
        .controls(format!("menu-{}", key.trim_start_matches("tb-")))
}

fn private_badge(t: &ThemeTokens) -> El {
    row()
        .key("tb-private-badge")
        .role("status")
        .label("Private browsing window")
        .h(24.0)
        .px(8.0)
        .gap(5.0)
        .center_y()
        .radius(t.radius_button)
        .fill(t.accent_soft)
        .border(1.0, t.accent.alpha(0.35))
        .child(icon(&SHIELD, 12.0).color(t.accent).a11y_hidden())
        .child(ui_text("Private", t, 11.0, 650.0, t.text).a11y_hidden())
}

fn zoom_indicator(s: &State, t: &ThemeTokens, percent: u32) -> El {
    let key = "zoom-indicator";
    let focused = s.focused_key.as_deref() == Some(key);
    let button = row()
        .key(key)
        .role("button")
        .label(format!("Zoom {percent}%"))
        .description("Zoom for this site. Click to reset.")
        .h(24.0)
        .px(7.0)
        .center_y()
        .radius(t.radius_button)
        .fill(t.control_hover)
        .hover(t.control_pressed)
        .press(t.divider)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
            s.zoom_reset()
        }))
        .child(ui_text(format!("{percent}%"), t, 11.0, 600.0, t.text_secondary).a11y_hidden());
    focus_border(button, t, focused, None)
}

fn window_minimize_button(s: &State, t: &ThemeTokens) -> El {
    let key = "tb-minimize";
    let focused = s.focused_key.as_deref() == Some(key);
    action_button(
        t,
        IconButtonSpec::new(key, "Minimize", &MINUS, focused),
        |_s, tx| tx.minimize(),
    )
}

fn window_maximize_button(s: &State, t: &ThemeTokens, maximized: bool) -> El {
    let key = "tb-maximize";
    let focused = s.focused_key.as_deref() == Some(key);
    let label = if maximized { "Restore" } else { "Maximize" };
    let glyph = if maximized { &COPY } else { &SQUARE };
    action_button(
        t,
        IconButtonSpec::new(key, label, glyph, focused),
        |_s, tx| tx.toggle_maximized(),
    )
}

fn window_close_button(s: &State, t: &ThemeTokens) -> El {
    let key = "tb-close";
    let focused = s.focused_key.as_deref() == Some(key);
    action_button(
        t,
        IconButtonSpec::new(key, "Close", &X, focused),
        |s, tx| {
            s.send_closing_extension_window_report();
            tx.quit();
        },
    )
}

fn address_bar(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, width: f32) -> El {
    let focused = s.address_focused || s.focused_key.as_deref() == Some("address-input");
    let active_url = s
        .browser
        .active_tab()
        .map(|tab| tab.url.as_str())
        .unwrap_or("");
    let secure = active_url.starts_with("https://") || active_url.starts_with("solene://");
    let site_icon = if secure { &LOCK } else { &GLOBE };

    let site_key = "site-controls";
    let site_focused = s.focused_key.as_deref() == Some(site_key);
    let site_button = action_button(
        t,
        IconButtonSpec::new(site_key, "Site controls", site_icon, site_focused)
            .size(26.0, 14.0)
            .description(s.site_security())
            .active(s.menu == Some(MenuKind::SiteControls)),
        |s, tx| {
            let _ = crate::state::run_action(s, "menu.site", None, tx);
        },
    )
    .has_popup(HasPopup::Menu)
    .expanded(s.menu == Some(MenuKind::SiteControls));

    let selected = s.selected_suggestion;
    let suggestion_count = s.suggestions_combined().len();
    let active_descendant = if s.suggestions_open && suggestion_count > 0 {
        Some(format!(
            "suggestion-{}",
            selected.min(suggestion_count.saturating_sub(1))
        ))
    } else {
        None
    };

    let style = input_font(t, 13.0, 400.0).lh(26.0);
    let mut input = text_input(&s.address_edit, style)
        .key("address-input")
        .role("textbox")
        .label("Address and search")
        .single_line()
        .align(if focused { Align::Start } else { Align::Center })
        .select_all_on_focus(true)
        .auto_complete(AutoComplete::List)
        .expanded(s.suggestions_open)
        .controls("suggestions")
        .grow(1.0)
        .min_w(0.0)
        .h(28.0)
        .px(4.0)
        .fill(Color::TRANSPARENT)
        .color(t.address_text)
        .placeholder(
            ui_label("Search or enter address", t),
            t.address_placeholder,
        )
        .on_edit(crate::shell::edit(|s: &mut State| &mut s.address_edit))
        .on_input_change(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
            s.on_address_typed();
        }))
        .on_input_key(crate::shell::on_key(
            |s: &mut State, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
                Key::Down => s.move_suggestion(1),
                Key::Up => s.move_suggestion(-1),
                Key::Escape if s.suggestions_open => {
                    s.close_suggestions();
                    true
                }
                _ => false,
            },
        ))
        .on_submit(crate::shell::on(|s: &mut State, tx: &mut Tx| {
            s.submit_address(tx)
        }));
    if let Some(key) = active_descendant {
        input = input.active_descendant(key);
    }

    let bookmarked = s.bookmarked_active();
    let bookmark_key = "bookmark-star";
    let bookmark_focused = s.focused_key.as_deref() == Some(bookmark_key);
    let can_bookmark = s.can_bookmark();
    let mut bookmark_spec = IconButtonSpec::new(
        bookmark_key,
        if bookmarked {
            "Remove bookmark"
        } else {
            "Bookmark this page"
        },
        &STAR,
        bookmark_focused,
    )
    .size(26.0, 14.0)
    .enabled(can_bookmark)
    .icon_color(if bookmarked {
        t.accent
    } else {
        t.text_secondary
    });
    if bookmarked {
        bookmark_spec = bookmark_spec.description("This page is bookmarked");
    }
    let bookmark =
        action_button(t, bookmark_spec, |s, _tx| s.toggle_bookmark_active()).checked(bookmarked);

    let bar = row()
        .key("address-bar")
        .role("group")
        .label("Address bar")
        .no_window_drag()
        .w(width)
        .h(ADDRESS_HEIGHT)
        .pl(2.0)
        .pr(2.0)
        .gap(2.0)
        .center_y()
        .radius(t.radius_address)
        .fill(t.address_bg)
        .on_background_press(crate::shell::on(|_s: &mut State, tx: &mut Tx| {
            tx.focus("address-input", true)
        }))
        .child(site_button)
        .child(input)
        .child(bookmark);
    let bar = focus_border(bar, t, focused, Some(t.address_border));
    let _ = cx;
    bar
}

pub(crate) fn suggestions_panel(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, win_w: f32) -> El {
    let metrics = toolbar_metrics(s, t, cx, win_w);
    let list = s.suggestions_combined();
    if list.is_empty() {
        return el().key("suggestions-empty");
    }
    let selected = s.selected_suggestion.min(list.len() - 1);
    let mut panel = col()
        .key("suggestions")
        .role("listbox")
        .label("Address suggestions")
        .anchored_fit("address-bar", Side::Bottom, Align::Start, 6.0)
        .w(metrics.address_w)
        .max_h(360.0)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .radius(t.radius_card)
        .padding(4.0)
        .gap(1.0)
        .shadow(
            6.0,
            18.0,
            Color::BLACK.alpha(if t.dark { 0.45 } else { 0.14 }),
        );
    for (index, suggestion) in list.iter().enumerate() {
        let is_selected = index == selected;
        let key = format!("suggestion-{index}");
        let glyph = if suggestion.search { &SEARCH } else { &CLOCK };
        let item = row()
            .key(key)
            .role("option")
            .label(suggestion.title.clone())
            .description(format!("{} — {}", suggestion.subtitle, suggestion.url))
            .checked(is_selected)
            .focusable(false)
            .h(38.0)
            .w_full()
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(t.radius_button)
            .fill(if is_selected {
                t.tab_active_bg
            } else {
                Color::TRANSPARENT
            })
            .hover(if is_selected {
                t.tab_active_bg
            } else {
                t.tab_hover_bg
            })
            .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
                s.pick_suggestion(index, tx)
            }))
            .child(
                icon(glyph, 14.0)
                    .color(if is_selected { t.accent } else { t.text_muted })
                    .a11y_hidden(),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        ui_text(suggestion.title.clone(), t, 12.5, 500.0, t.text)
                            .truncate()
                            .a11y_hidden(),
                    )
                    .child(
                        ui_text(suggestion.subtitle.clone(), t, 11.0, 400.0, t.text_muted)
                            .truncate()
                            .a11y_hidden(),
                    ),
            );
        panel = panel.child(item);
    }
    panel
}
