//! The menus that open from the toolbar.

use rune::{Align, Color, El, Side, Tx, el, row};
use solene_core::Place;

use super::plan::Item as Shown;
use super::{Ui, is_ready};
use crate::icons;
use crate::state::{MenuKind, State, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Item, Menu, sp};

/// Hang a menu or panel under `anchor`. A press outside or Escape closes it.
pub(super) fn hang(
    panel: El,
    anchor: &str,
    align: Align,
    close: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let x = match align {
        Align::End => 0.92,
        Align::Center => 0.5,
        _ => 0.08,
    };
    panel
        .anchored_fit(anchor.to_string(), Side::Bottom, align, 6.0)
        .origin(x, 0.0)
        .modal_tx(true, crate::shell::on(close))
}

pub(super) fn panel(
    s: &State,
    t: &ThemeTokens,
    kind: MenuKind,
    hidden: &[Shown],
    anchor: &str,
) -> El {
    let menu = match kind {
        MenuKind::Main if s.parts.toolbar.more => more_tools(s, t),
        MenuKind::Main => main_menu(s, t, hidden),
        MenuKind::Profile => data_menu(s, t),
        MenuKind::Extensions => extensions_menu(s, t),
    };
    hang(
        menu.build().label(kind.label()),
        anchor,
        Align::End,
        |s, tx| s.close_menu(Some(tx)),
    )
}

/// Capitals of one width need more room.
fn wide(t: &ThemeTokens, width: f32) -> f32 {
    if t.square { width + 44.0 } else { width }
}

/// An item for an action, unless nothing carries it out yet.
fn run<'t>(menu: Menu<'t>, s: &State, action: &'static str, icon: &'static rune::Icon) -> Menu<'t> {
    if is_ready(action) {
        menu.run(s, action, icon)
    } else {
        menu
    }
}

/// [`run`] for what needs a web page in front.
fn page<'t>(
    menu: Menu<'t>,
    s: &State,
    action: &'static str,
    icon: &'static rune::Icon,
) -> Menu<'t> {
    if !is_ready(action) {
        return menu;
    }
    let item = Item::action(s, action).icon(icon).enabled(s.shows_web());
    menu.item(item, move |s, tx| {
        s.close_menu(Some(tx));
        run_action(s, action, None, tx);
    })
}

fn main_menu<'t>(s: &State, t: &'t ThemeTokens, hidden: &[Shown]) -> Menu<'t> {
    let mut menu = moved_here(s, Menu::new(t, "menu-main").width(wide(t, 288.0)), hidden).line();
    menu = run(menu, s, "tab.new", &icons::PLUS);
    menu = run(menu, s, "window.new", &icons::APP_WINDOW);
    menu = run(menu, s, "window.private", &icons::VENETIAN_MASK).line();
    menu = run(menu, s, "history.open", &icons::HISTORY);
    menu = run(menu, s, "bookmarks.open", &icons::BOOKMARK);
    menu = run(menu, s, "downloads.open", &icons::DOWNLOAD);
    menu = run(menu, s, "passwords.open", &icons::KEY_ROUND).line();
    menu = menu.custom(zoom_row(s, t)).line();
    menu = page(menu, s, "find.open", &icons::TEXT_SEARCH);
    menu = page(menu, s, "page.print", &icons::PRINTER);
    menu = page(menu, s, "page.screenshot", &icons::CAMERA);
    menu = page(menu, s, "page.reader", &icons::BOOK_OPEN);
    menu = page(menu, s, "page.save", &icons::DOWNLOAD);
    menu = menu
        .item(
            Item::new("menu-more", "More tools").icon(&icons::SLIDERS_HORIZONTAL),
            |s, tx| {
                s.parts.toolbar.more = true;
                tx.focus("menu-more-back", tx.by_keys());
                tx.motion(s.motion().quick());
            },
        )
        .line();
    menu = run(menu, s, "extensions.manage", &icons::PUZZLE);
    menu = run(menu, s, "settings.open", &icons::SETTINGS);
    menu = run(menu, s, "shortcuts.open", &icons::KEYBOARD).line();
    if s.parts.updates.is_ready() {
        menu = menu.item(
            Item::new("menu-update", "Restart to update").icon(&icons::REFRESH_CW),
            crate::parts::updates::restart,
        );
    }
    run(menu, s, "window.quit", &icons::POWER)
}

fn more_tools<'t>(s: &State, t: &'t ThemeTokens) -> Menu<'t> {
    let mut menu = Menu::new(t, "menu-main")
        .width(wide(t, 288.0))
        .item(
            Item::new("menu-more-back", "More tools").icon(&icons::CHEVRON_LEFT),
            |s, tx| {
                s.parts.toolbar.more = false;
                tx.focus("menu-more", tx.by_keys());
                tx.motion(s.motion().quick());
            },
        )
        .line();
    menu = run(menu, s, "split.toggle", &icons::COLUMNS_2);
    menu = run(menu, s, "tasks.open", &icons::ACTIVITY);
    menu = page(menu, s, "page.devtools", &icons::TERMINAL);
    menu = page(menu, s, "page.source", &icons::FILE_CODE_2);
    menu = page(menu, s, "page.open_in_other_browser", &icons::EXTERNAL_LINK);
    run(menu, s, "diagnostics.open", &icons::MONITOR)
}

/// Buttons that didn't fit on the toolbar. The menu already has the others.
fn moved_here<'t>(s: &State, mut menu: Menu<'t>, hidden: &[Shown]) -> Menu<'t> {
    for item in hidden {
        menu = match item {
            Shown::Button(name) => match name.as_str() {
                "forward" => {
                    let item = Item::action(s, "page.forward")
                        .icon(&icons::ARROW_RIGHT)
                        .enabled(s.history().1);
                    menu.item(item, |s, tx| {
                        s.close_menu(Some(tx));
                        run_action(s, "page.forward", None, tx);
                    })
                }
                "reload" => run(menu, s, "page.reload", &icons::ROTATE_CW),
                "sidebar" => run(menu, s, "sidebar.toggle", &icons::PANEL_LEFT),
                "home" => run(menu, s, "page.home", &icons::HOUSE),
                "palette" => run(menu, s, "palette.open", &icons::COMMAND),
                _ => menu,
            },
            Shown::Extension(index) => {
                let Some(extension) = s.extensions.toolbar.get(*index) else {
                    continue;
                };
                let id = extension.extension_id.clone();
                let item = Item::new(format!("menu-ext-{index}"), extension.title())
                    .icon(&icons::PUZZLE)
                    .enabled(extension.action.enabled);
                menu.item(item, move |s, tx| {
                    s.close_menu(Some(tx));
                    s.extension_click_action(&id);
                })
            }
            Shown::Private => menu,
        };
    }
    menu
}

fn zoom_row(s: &State, t: &ThemeTokens) -> El {
    let web = s.shows_web();
    let percent = s.active_zoom_percent().unwrap_or(100);
    let small = |key: &str, name: &str, icon, action: &'static str, enabled: bool| {
        IconButton::new(key, name, icon)
            .small()
            .action(s, action)
            .enabled(enabled)
            .color(t.text_secondary)
            .build(t, move |s, tx| {
                run_action(s, action, None, tx);
            })
    };
    let reset = row()
        .key("menu-zoom-reset")
        .role("button")
        .label(format!("Zoom {percent}%. Reset"))
        .h(ui::SMALL_CONTROL)
        .w(48.0)
        .center()
        .on_press(crate::shell::on(|s: &mut State, tx: &mut Tx| {
            run_action(s, "zoom.reset", None, tx);
        }))
        .child(
            ui::number(
                t,
                format!("{percent}%"),
                ui::size::SMALL,
                ui::MEDIUM,
                t.text,
            )
            .a11y_hidden(),
        );
    let reset = ui::pressable(
        t,
        ui::rounded(t, reset, t.radius_button * 0.8),
        Color::TRANSPARENT,
        web,
    );
    row()
        .w_full()
        .h(32.0)
        .pl(sp(t, 10.0))
        .pr(3.0)
        .gap(2.0)
        .center_y()
        .child(ui::glyph(&icons::ZOOM_IN, ui::ICON, t.text_secondary))
        .child(el().w(sp(t, 6.0)))
        .child(ui::words(t, "Zoom", ui::size::BODY, ui::MEDIUM, t.text))
        .child(ui::grow())
        .child(small(
            "menu-zoom-out",
            "Zoom out",
            &icons::MINUS,
            "zoom.out",
            web,
        ))
        .child(reset)
        .child(small(
            "menu-zoom-in",
            "Zoom in",
            &icons::PLUS,
            "zoom.in",
            web,
        ))
        .child(row().px(4.0).child(el().size(1.0, 16.0).fill(t.divider)))
        .child(
            IconButton::new("menu-window.fullscreen", "Full screen", &icons::MAXIMIZE)
                .small()
                .action(s, "window.fullscreen")
                .color(t.text_secondary)
                .build(t, |s, tx| {
                    s.close_menu(Some(tx));
                    run_action(s, "window.fullscreen", None, tx);
                }),
        )
}

/// There are no accounts, so this is what Solene keeps on this computer.
fn data_menu<'t>(s: &State, t: &'t ThemeTokens) -> Menu<'t> {
    let mut menu = Menu::new(t, "menu-profile")
        .width(wide(t, 264.0))
        .title("Kept on this computer");
    menu = run(menu, s, "bookmarks.open", &icons::BOOKMARK);
    menu = run(menu, s, "history.open", &icons::HISTORY);
    menu = run(menu, s, "downloads.open", &icons::DOWNLOAD);
    menu = run(menu, s, "passwords.open", &icons::KEY_ROUND).line();
    menu = run(menu, s, "bookmarks.import", &icons::UPLOAD);
    run(menu, s, "data.clear", &icons::TRASH_2)
}

fn extensions_menu<'t>(s: &State, t: &'t ThemeTokens) -> Menu<'t> {
    let mut menu = Menu::new(t, "menu-extensions").width(wide(t, 264.0));
    let installed = &s.extensions.installed;
    menu = menu.title(if installed.is_empty() {
        "No extensions yet"
    } else {
        "Extensions"
    });
    for (index, extension) in installed.iter().enumerate() {
        let name = extension.name.trim();
        let name = if name.is_empty() { &extension.id } else { name };
        let mut item = Item::new(format!("extensions-item-ext-{index}"), name).icon(&icons::PUZZLE);
        if extension.status_label() != "Loaded" {
            item = item.note(extension.status_label());
        }
        // The ones with a button do what it does, the others lead to their settings.
        let clicks = s
            .extensions
            .toolbar
            .iter()
            .any(|button| button.extension_id == extension.id && button.action.enabled);
        let id = extension.id.clone();
        menu = menu.item(item, move |s, tx| {
            s.close_menu(Some(tx));
            if clicks {
                s.extension_click_action(&id);
            } else {
                run_action(s, "extensions.manage", None, tx);
            }
        });
    }
    menu.line()
        .item(
            Item::action(s, "extensions.install")
                .key("extensions-item-install")
                .icon(&icons::PACKAGE),
            |s, tx| {
                s.close_menu(Some(tx));
                run_action(s, "extensions.install", None, tx);
            },
        )
        .item(
            Item::action(s, "extensions.manage")
                .key("extensions-item-manage")
                .name("Manage extensions")
                .icon(&icons::SETTINGS),
            |s, tx| {
                s.close_menu(Some(tx));
                run_action(s, "extensions.manage", None, tx);
            },
        )
}

/// The pages behind or ahead of this one.
pub(super) fn places(s: &State, t: &ThemeTokens, anchor: &str, back: bool) -> El {
    const MOST: usize = 12;
    let mut menu = Menu::new(t, format!("{anchor}-places")).width(300.0);
    let named = |place: &&Place| !(place.url.is_empty() && place.title.is_empty());
    let places = s.parts.toolbar.places.iter().filter(named).take(MOST);
    for (index, place) in places.enumerate() {
        let name = if place.title.is_empty() {
            crate::state::fallback_title(&place.url)
        } else {
            place.title.clone()
        };
        let mark = match s.site_icon(&place.url) {
            Some(pixels) => ui::favicon(t, ui::Mark::Picture(&pixels), 16.0),
            None if place.position.is_none() => ui::glyph(
                super::address::own_page_icon(&place.url),
                16.0,
                t.text_secondary,
            ),
            None => ui::glyph(&icons::GLOBE, 16.0, t.text_secondary),
        };
        let place = place.clone();
        menu = menu.marked(
            Item::new(format!("place-{index}"), name).plain(),
            mark,
            move |s, tx| {
                s.close_popover(tx);
                s.jump_to(&place);
            },
        );
    }
    let title = if back {
        "Pages before this one"
    } else {
        "Pages after this one"
    };
    hang(menu.build().label(title), anchor, Align::Start, |s, tx| {
        s.close_popover(tx)
    })
}

/// The right-click menu of the address field, where the pointer is.
pub(super) fn field_menu(s: &State, t: &ThemeTokens) -> El {
    let ui: &Ui = &s.parts.toolbar;
    let selected = !s.address_edit.selected().is_empty();
    let menu = Menu::new(t, "address-menu")
        .width(wide(t, 232.0))
        .item(
            Item::new("address-cut", "Cut").enabled(selected),
            |s, tx| s.address_menu_edit(tx, true),
        )
        .item(
            Item::new("address-copy-text", "Copy").enabled(selected),
            |s, tx| s.address_menu_edit(tx, false),
        )
        .item(Item::new("address-paste", "Paste"), |s, tx| {
            s.address_paste(tx, false)
        })
        .item(
            Item::action(s, "address.paste_go").name("Paste and go"),
            |s, tx| s.address_paste(tx, true),
        )
        .line()
        .item(
            Item::action(s, "address.copy")
                .name("Copy page link")
                .enabled(s.shows_web()),
            |s, tx| {
                s.close_address_menu(tx);
                run_action(s, "address.copy", None, tx);
            },
        )
        .item(
            Item::new("address-select-all", "Select all").enabled(!s.address_edit.text.is_empty()),
            |s, tx| {
                s.close_address_menu(tx);
                let end = s.address_edit.text.len();
                s.address_edit.set_selection(0, end);
            },
        );
    menu.build()
        .label("Address field")
        .anchored_rect_fit(
            [ui.menu_at.0, ui.menu_at.1, 0.0, 0.0],
            Side::Bottom,
            Align::Start,
            2.0,
        )
        .origin(0.0, 0.0)
        .modal_tx(
            true,
            crate::shell::on(|s: &mut State, tx: &mut Tx| s.close_address_menu(tx)),
        )
}
