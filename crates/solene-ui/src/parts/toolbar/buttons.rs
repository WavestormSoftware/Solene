//! The buttons that `toolbar.left` and `toolbar.right` can name.

use std::time::Duration;

use rune::{Color, El, HasPopup, Icon, PointerEvent, Side, Tx, el, row};

use super::plan::Item;
use super::{is_ready, menus};
use crate::icons;
use crate::shell::{on, on1};
use crate::state::{MenuKind, State, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton};

/// Every name that can stand in the config, with what Settings calls it.
pub(crate) const BUTTONS: &[(&str, &str)] = &[
    ("sidebar", "Sidebar"),
    ("back", "Back"),
    ("forward", "Forward"),
    ("reload", "Reload"),
    ("home", "Homepage"),
    ("newtab", "New tab"),
    ("downloads", "Downloads"),
    ("bookmarks", "Bookmarks"),
    ("history", "History"),
    ("passwords", "Passwords"),
    ("reader", "Reader view"),
    ("screenshot", "Screenshot"),
    ("split", "Split view"),
    ("palette", "Command palette"),
    ("extensions", "Extensions"),
    ("profile", "Your data"),
    ("menu", "Menu"),
];

/// Buttons that only run an action.
fn simple(name: &str) -> Option<(&'static str, &'static Icon)> {
    Some(match name {
        "sidebar" => ("sidebar.toggle", &icons::PANEL_LEFT),
        "back" => ("page.back", &icons::ARROW_LEFT),
        "forward" => ("page.forward", &icons::ARROW_RIGHT),
        "reload" => ("page.reload", &icons::ROTATE_CW),
        "home" => ("page.home", &icons::HOUSE),
        "newtab" => ("tab.new", &icons::PLUS),
        "bookmarks" => ("bookmarks.open", &icons::BOOKMARK),
        "history" => ("history.open", &icons::HISTORY),
        "passwords" => ("passwords.open", &icons::KEY_ROUND),
        "reader" => ("page.reader", &icons::BOOK_OPEN),
        "screenshot" => ("page.screenshot", &icons::CAMERA),
        "split" => ("split.toggle", &icons::COLUMNS_2),
        "palette" => ("palette.open", &icons::COMMAND),
        _ => return None,
    })
}

/// Its picture, for the editor in Settings.
pub(crate) fn button_picture(name: &str) -> &'static Icon {
    match name {
        "downloads" => &icons::DOWNLOAD,
        "extensions" => &icons::PUZZLE,
        "profile" => &icons::USER,
        "menu" => &icons::ELLIPSIS,
        _ => simple(name).map_or(&icons::SQUARE, |(_, icon)| icon),
    }
}

/// Whether pressing the button does something. Settings offers only these.
pub(crate) fn button_is_ready(name: &str) -> bool {
    simple(name).is_none_or(|(action, _)| is_ready(action))
}

/// The menu that a button opens.
pub(super) fn menu_of(item: &Item) -> Option<MenuKind> {
    match item {
        Item::Button(name) => match name.as_str() {
            "menu" => Some(MenuKind::Main),
            "extensions" => Some(MenuKind::Extensions),
            "profile" => Some(MenuKind::Profile),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn is_available(s: &State, t: &ThemeTokens, name: &str) -> bool {
    match name {
        "downloads" => crate::parts::downloads::button(s, t).is_some(),
        "extensions" | "profile" | "menu" => true,
        _ => simple(name).is_some() && button_is_ready(name),
    }
}

/// `hidden` is what the main menu has to offer instead.
pub(super) fn build(
    s: &State,
    t: &ThemeTokens,
    item: &Item,
    roomy: bool,
    hidden: &[Item],
) -> Option<El> {
    let name = match item {
        Item::Private => return Some(private(t, roomy)),
        Item::Extension(index) => return extension(s, t, *index),
        Item::Button(name) => name.as_str(),
    };
    match name {
        "downloads" => crate::parts::downloads::button(s, t),
        "extensions" => Some(menu_button(s, t, MenuKind::Extensions, &icons::PUZZLE, &[])),
        "profile" => Some(menu_button(s, t, MenuKind::Profile, &icons::USER, &[])),
        "menu" => Some(menu_button(s, t, MenuKind::Main, &icons::ELLIPSIS, hidden)),
        "back" | "forward" => Some(step(s, t, name == "back")),
        "reload" => Some(reload(s, t)),
        _ => {
            let (action, icon) = simple(name)?;
            let title = match name {
                "sidebar" if s.config.layout.collapsed => "Show sidebar",
                "sidebar" => "Hide sidebar",
                _ => solene_core::action_label(action),
            };
            Some(
                IconButton::new(format!("tb-{name}"), title, icon)
                    .on_shell(true)
                    .action(s, action)
                    .build(t, move |s, tx| {
                        run_action(s, action, None, tx);
                    }),
            )
        }
    }
}

fn step(s: &State, t: &ThemeTokens, back: bool) -> El {
    let (key, title, action, icon) = if back {
        ("tb-back", "Back", "page.back", &icons::ARROW_LEFT)
    } else {
        ("tb-forward", "Forward", "page.forward", &icons::ARROW_RIGHT)
    };
    let (can_back, can_forward) = s.history();
    let enabled = if back { can_back } else { can_forward };
    let open = s.popover.as_deref() == Some(key);
    let mut button = IconButton::new(key, title, icon)
        .on_shell(true)
        .action(s, action)
        .enabled(enabled)
        .active(open)
        .build(t, move |s, tx| {
            run_action(s, action, None, tx);
        });
    if enabled {
        button = button
            .description("Hold for the pages before and after this one")
            .has_popup(HasPopup::Menu)
            .expanded(open)
            .long_press_delay(Duration::from_millis(400))
            .on_long_press(on1(move |s: &mut State, _: PointerEvent, tx: &mut Tx| {
                s.open_places(back, tx)
            }))
            .on_secondary_press(on1(
                move |s: &mut State, _: rune::PointerPress, tx: &mut Tx| s.open_places(back, tx),
            ));
    }
    if open {
        button = button.portal(ui::ROOT, menus::places(s, t, key, back));
    }
    button
}

fn reload(s: &State, t: &ThemeTokens) -> El {
    let loading = s.active_is_loading();
    let (title, icon, action) = if loading {
        ("Stop loading", &icons::X, "page.stop")
    } else {
        ("Reload", &icons::ROTATE_CW, "page.reload")
    };
    IconButton::new("tb-reload", title, icon)
        .on_shell(true)
        .action(s, action)
        .enabled(s.can_reload())
        .build(t, |s, tx| {
            let action = if s.active_is_loading() {
                "page.stop"
            } else {
                "page.reload"
            };
            run_action(s, action, None, tx);
        })
}

fn menu_button(
    s: &State,
    t: &ThemeTokens,
    kind: MenuKind,
    icon: &'static Icon,
    hidden: &[Item],
) -> El {
    let open = s.menu == Some(kind);
    let action = kind.action();
    let mut button = IconButton::new(kind.trigger_key(), kind.label(), icon)
        .on_shell(true)
        .action(s, action)
        .active(open)
        .build(t, move |s, tx| {
            run_action(s, action, None, tx);
        })
        .has_popup(HasPopup::Menu)
        .expanded(open);
    // The popup of a button that moved into the menu opens from here.
    for item in hidden {
        if let Item::Extension(index) = item {
            button = button.child(
                el().key(extension_key(*index))
                    .absolute(0.0, 0.0)
                    .size(ui::CONTROL, ui::CONTROL),
            );
        }
    }
    if open {
        button = button.portal(
            ui::ROOT,
            menus::panel(s, t, kind, hidden, kind.trigger_key()),
        );
    }
    button
}

fn private(t: &ThemeTokens, roomy: bool) -> El {
    let mut badge = row()
        .key("tb-private-badge")
        .role("status")
        .label("Private window")
        .h(24.0)
        .gap(6.0)
        .center()
        .fill(t.text.alpha(0.09))
        .child(ui::glyph(&icons::VENETIAN_MASK, 14.0, t.text_secondary));
    badge = if roomy {
        badge.px(9.0).child(
            ui::words(t, "Private", ui::size::SMALL, ui::MEDIUM, t.text_secondary).a11y_hidden(),
        )
    } else {
        ui::tooltip(
            t,
            badge.w(ui::CONTROL),
            "Private window".to_string(),
            None,
            Side::Bottom,
        )
    };
    ui::rounded(t, badge, 8.0)
}

pub(super) fn extension_key(index: usize) -> String {
    format!("tb-ext-action-{index}")
}

fn extension(s: &State, t: &ThemeTokens, index: usize) -> Option<El> {
    let item = s.extensions.toolbar.get(index)?;
    let enabled = item.action.enabled;
    let title = item.title();
    let count = item.action.badge_text.trim();
    let label = if count.is_empty() {
        format!("Extension: {title}")
    } else {
        format!("Extension: {title} ({count})")
    };
    let picture = match s.extensions.icon_pixels(&item.extension_id) {
        Some(pixels) => ui::favicon(t, ui::Mark::Picture(pixels), 16.0),
        None => ui::favicon(
            t,
            ui::Mark::Letter {
                title: &title,
                host: &item.extension_id,
            },
            16.0,
        ),
    };
    let base = el()
        .key(extension_key(index))
        .role("button")
        .label(label)
        .size(ui::CONTROL, ui::CONTROL)
        .center();
    let base = ui::rounded(t, base, t.radius_button);
    let mut button = ui::pressable(t, base, Color::TRANSPARENT, enabled).child(picture);
    if enabled {
        let id = item.extension_id.clone();
        button = button
            .press_scale(0.94)
            .on_press(on(move |s: &mut State, _: &mut Tx| {
                s.extension_click_action(&id)
            }));
    }
    if !count.is_empty() {
        let (fill, ink) = crate::parts::extras::badge_colors(&item.action, t);
        button = button.child(
            row()
                .key(format!("tb-ext-badge-{index}"))
                .absolute(16.0, 2.0)
                .min_w(14.0)
                .h(14.0)
                .px(3.0)
                .center()
                .radius(ui::radius(t, 7.0))
                .fill(fill)
                .child(ui::number(t, count, 9.0, ui::STRONG, ink).a11y_hidden()),
        );
    }
    Some(ui::tooltip(t, button, title, None, Side::Bottom))
}
