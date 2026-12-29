//! Toolbar menu and site-controls popovers.

use rune::{Color, El, Icon, Side, Tx, col, el, icon, row, text};
use solene_core::{AddressShows, action_label};

use crate::icons::{INFO, PIN, PIN_OFF, PLUS, PUZZLE, ROTATE_CW, SETTINGS, SHIELD, X};
use crate::state::{MenuKind, State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, sp, ui_font, ui_label, ui_text};

pub(crate) fn menu_scrim(t: &ThemeTokens) -> El {
    el().key("menu-scrim")
        .role("presentation")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .hit()
        .fill(t.page_bg.alpha(0.01))
        .on_background_press(crate::shell::on(|s: &mut State, tx: &mut Tx| {
            s.close_menu(Some(tx))
        }))
        .a11y_hidden()
}

pub(crate) fn menu_panel(s: &State, t: &ThemeTokens) -> El {
    let Some(kind) = s.menu else {
        return el().key("menu-empty");
    };
    let (anchor_key, side_align, width) = match kind {
        MenuKind::Main => ("tb-main-menu", Side::Bottom, 236.0),
        MenuKind::Profile => ("tb-profile", Side::Bottom, 236.0),
        MenuKind::Extensions => ("tb-extensions", Side::Bottom, 236.0),
        MenuKind::SiteControls => ("site-controls", Side::Bottom, 264.0),
    };
    let panel = col()
        .key(format!("menu-{}", kind_label_id(kind)))
        .role("menu")
        .label(kind.label())
        .anchored(anchor_key, side_align, rune::Align::End, 6.0)
        .w(width)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .radius(t.radius_card)
        .padding(sp(t, 6.0))
        .gap(sp(t, 2.0))
        .shadow(
            6.0,
            18.0,
            Color::BLACK.alpha(if t.dark { 0.45 } else { 0.14 }),
        )
        .on_escape(crate::shell::on(|s: &mut State, tx: &mut Tx| {
            s.close_menu(Some(tx))
        }));

    match kind {
        MenuKind::Main => main_menu(s, t, panel),
        MenuKind::Profile => profile_menu(s, t, panel),
        MenuKind::Extensions => extensions_menu(s, t, panel),
        MenuKind::SiteControls => site_menu(s, t, panel),
    }
}

fn kind_label_id(kind: MenuKind) -> &'static str {
    match kind {
        MenuKind::Main => "main",
        MenuKind::Profile => "profile",
        MenuKind::Extensions => "extensions",
        MenuKind::SiteControls => "site",
    }
}

fn section_header(title: impl Into<String>, detail: impl Into<String>, t: &ThemeTokens) -> El {
    col()
        .key("menu-header")
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(2.0)
        .child(ui_text(title, t, 12.5, 600.0, t.text))
        .child(
            ui_text(detail, t, 11.0, 400.0, t.text_muted)
                .wrap()
                .a11y_hidden(),
        )
}

fn separator(t: &ThemeTokens) -> El {
    row()
        .w_full()
        .py(3.0)
        .child(el().w_full().h(1.0).fill(t.divider).a11y_hidden())
}

struct MenuItem {
    key: String,
    label: String,
    detail: Option<String>,
    glyph: Option<&'static Icon>,
    enabled: bool,
}

impl MenuItem {
    fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        detail: Option<String>,
        glyph: Option<&'static Icon>,
        enabled: bool,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            detail,
            glyph,
            enabled,
        }
    }
}

fn menu_item(
    s: &State,
    t: &ThemeTokens,
    panel: El,
    item_spec: MenuItem,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let MenuItem {
        key,
        label,
        detail,
        glyph,
        enabled,
    } = item_spec;
    let focused = s.focused_key.as_deref() == Some(key.as_str());
    let color = if enabled { t.text } else { t.text_muted };
    let hover = if enabled {
        t.control_hover
    } else {
        Color::TRANSPARENT
    };
    let press = if enabled {
        t.control_pressed
    } else {
        Color::TRANSPARENT
    };
    let mut item = row()
        .key(key.clone())
        .role("menuitem")
        .label(label.clone())
        .h(32.0)
        .w_full()
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(hover)
        .press(press)
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return();
    if let Some(detail_text) = &detail {
        item = item.description(detail_text.clone());
    }
    if enabled {
        item = item.on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_press(s, tx);
        }));
    }
    if let Some(glyph_static) = glyph {
        item = item.child(icon(glyph_static, 14.0).color(color).a11y_hidden());
    }
    item = item.child(
        ui_text(label, t, 12.5, 500.0, color)
            .grow(1.0)
            .min_w(0.0)
            .truncate()
            .a11y_hidden(),
    );
    if let Some(detail_text) = detail {
        item = item.child(
            text(ui_label(detail_text, t))
                .font(ui_font(t, 11.0, 400.0))
                .color(t.text_muted)
                .a11y_hidden(),
        );
    }
    let item = focus_border(item, t, focused && enabled, None);
    panel.child(item)
}

fn run_menu_action(s: &mut State, tx: &mut Tx, action: &'static str) {
    s.close_menu(Some(tx));
    let _ = crate::state::run_action(s, action, None, tx);
}

fn main_menu(s: &State, t: &ThemeTokens, mut panel: El) -> El {
    let shortcut_new = s
        .shortcut_label("tab.new")
        .unwrap_or_else(|| "Ctrl+T".to_string());
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-newtab",
            action_label("tab.new"),
            Some(shortcut_new),
            Some(&PLUS),
            true,
        ),
        |s, tx| run_menu_action(s, tx, "tab.new"),
    );
    let active = s.browser.active_tab();
    let pinned = active.is_some_and(|tab| tab.pinned);
    let pin_label = if pinned { "Unpin tab" } else { "Pin tab" };
    let pin_icon = if pinned { &PIN_OFF } else { &PIN };
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-pin",
            pin_label,
            None,
            Some(pin_icon),
            active.is_some(),
        ),
        |s, tx| run_menu_action(s, tx, "tab.pin"),
    );
    let reload_enabled = s.can_reload();
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-reload",
            if s.active_is_loading() {
                "Stop loading"
            } else {
                action_label("page.reload")
            },
            s.shortcut_label("page.reload"),
            Some(&ROTATE_CW),
            reload_enabled,
        ),
        |s, tx| run_menu_action(s, tx, "page.reload"),
    );
    panel = panel.child(separator(t));
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-history",
            action_label("history.open"),
            None,
            None,
            true,
        ),
        |s, tx| run_menu_action(s, tx, "history.open"),
    );
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-downloads",
            action_label("downloads.open"),
            None,
            None,
            true,
        ),
        |s, tx| run_menu_action(s, tx, "downloads.open"),
    );
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-settings",
            action_label("settings.open"),
            None,
            Some(&SETTINGS),
            true,
        ),
        |s, tx| run_menu_action(s, tx, "settings.open"),
    );
    panel = panel.child(separator(t));
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-quit",
            action_label("window.quit"),
            None,
            Some(&X),
            true,
        ),
        |s, tx| run_menu_action(s, tx, "window.quit"),
    );
    panel
}

fn profile_menu(s: &State, t: &ThemeTokens, mut panel: El) -> El {
    panel = panel.child(section_header(
        "Local profile",
        "Not signed in. Profiles and sync arrive later.",
        t,
    ));
    panel = panel.child(separator(t));
    for (key, action) in [
        ("profile-item-history", "history.open"),
        ("profile-item-bookmarks", "bookmarks.open"),
        ("profile-item-private", "window.private"),
        ("profile-item-settings", "settings.open"),
    ] {
        panel = menu_item(
            s,
            t,
            panel,
            MenuItem::new(key, action_label(action), None, None, true),
            move |s, tx| run_menu_action(s, tx, action),
        );
    }
    panel = panel.child(separator(t));
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "profile-item-import-bookmarks",
            action_label("bookmarks.import"),
            None,
            None,
            true,
        ),
        |s, tx| run_menu_action(s, tx, "bookmarks.import"),
    );
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "menu-item-open-other-browser",
            action_label("page.open_in_other_browser"),
            None,
            None,
            true,
        ),
        |s, tx| run_menu_action(s, tx, "page.open_in_other_browser"),
    );
    panel
}

fn extensions_menu(s: &State, t: &ThemeTokens, mut panel: El) -> El {
    let count = s.extensions.installed.len();
    let detail = match count {
        0 => "No extensions installed.".to_string(),
        1 => "1 installed extension".to_string(),
        count => format!("{count} installed extensions"),
    };
    panel = panel.child(section_header("Extensions", detail, t));
    if !s.extensions.installed.is_empty() {
        for (index, extension) in s.extensions.installed.iter().enumerate() {
            let name = if extension.name.trim().is_empty() {
                extension.id.clone()
            } else {
                extension.name.clone()
            };
            let detail = if extension.version.trim().is_empty() {
                extension.status_label().to_string()
            } else {
                format!(
                    "v{} · {}",
                    extension.version.trim(),
                    extension.status_label()
                )
            };
            panel = menu_item(
                s,
                t,
                panel,
                MenuItem::new(
                    format!("extensions-item-ext-{index}"),
                    name,
                    Some(detail),
                    Some(&PUZZLE),
                    true,
                ),
                |s, tx| run_menu_action(s, tx, "extensions.manage"),
            );
        }
        panel = panel.child(separator(t));
    } else {
        panel = panel.child(separator(t));
    }
    for (key, action, label, glyph) in [
        (
            "extensions-item-install",
            "extensions.install",
            "Install from file…",
            Some(&SHIELD),
        ),
        (
            "extensions-item-manage",
            "extensions.manage",
            action_label("extensions.manage"),
            Some(&INFO),
        ),
    ] {
        panel = menu_item(
            s,
            t,
            panel,
            MenuItem::new(key, label, None, glyph, true),
            move |s, tx| run_menu_action(s, tx, action),
        );
    }
    panel
}

fn site_menu(s: &State, t: &ThemeTokens, mut panel: El) -> El {
    let tab = s.browser.active_tab();
    let url = tab.map(|tab| tab.url.as_str()).unwrap_or("");
    let host = host_of_url(url);
    let heading = if host.is_empty() {
        if tab.is_some_and(|tab| tab.is_new_tab()) {
            "New Tab".to_string()
        } else {
            "Solene".to_string()
        }
    } else {
        host
    };
    let security = s.site_security();
    let url_line = match s.config.toolbar.address_shows {
        AddressShows::Host => heading.clone(),
        AddressShows::Full => {
            if url.is_empty() {
                heading.clone()
            } else {
                url.to_string()
            }
        }
    };
    panel = panel.child(section_header(heading, security, t));
    if !url_line.is_empty() {
        panel = panel.child(
            col().px(8.0).pb(4.0).child(
                ui_text(url_line, t, 11.0, 400.0, t.text_muted)
                    .truncate()
                    .a11y_hidden(),
            ),
        );
    }
    panel = panel.child(separator(t));
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "site-item-cookies",
            "Cookies and site data",
            Some("Phase 3".to_string()),
            Some(&SHIELD),
            true,
        ),
        |s, tx| {
            s.close_menu(Some(tx));
        },
    );
    panel = menu_item(
        s,
        t,
        panel,
        MenuItem::new(
            "site-item-permissions",
            "Site permissions",
            Some("Phase 3".to_string()),
            Some(&INFO),
            true,
        ),
        |s, tx| {
            s.close_menu(Some(tx));
        },
    );
    panel
}
