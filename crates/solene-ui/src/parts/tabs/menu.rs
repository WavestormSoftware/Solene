//! The right-click menus of tabs, groups and the empty space.

use rune::{Align, El, Side, Tx};
use solene_core::TabId;

use super::groups;
use crate::icons;
use crate::shell::{Ask, on};
use crate::state::{State, is_http_or_https};
use crate::theme::ThemeTokens;
use crate::ui::{self, Item, Menu};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum About {
    Tab(TabId),
    Group(i64),
    Space,
}

pub(super) struct Open {
    pub(super) about: About,
    pub(super) at: [f32; 2],
}

const KEY: &str = "tab-menu";

/// Keeps the words of variants in line with those above.
static BLANK: rune::Icon = rune::Icon::svg(
    "TAB_MENU_BLANK",
    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"></svg>"#,
);

pub(super) fn open(s: &mut State, about: About, at: [f32; 2], tx: &mut Tx) {
    if let About::Tab(id) = about
        && !s.parts.tabs.picked.contains(&id)
    {
        s.unpick();
    }
    s.parts.tabs.preview = None;
    s.parts.tabs.menu = Some(Open { about, at });
    tx.motion(s.motion().standard());
}

fn close(s: &mut State, tx: &mut Tx) {
    if s.parts.tabs.menu.take().is_some() {
        tx.motion(s.motion().quick());
    }
}

/// An item that closes the menu first.
fn pick(run: impl Fn(&mut State, &mut Tx) + 'static) -> impl Fn(&mut State, &mut Tx) + 'static {
    move |s, tx| {
        close(s, tx);
        run(s, tx);
        tx.motion(s.motion().standard());
    }
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    let Open { about, at } = s.parts.tabs.menu.as_ref()?;
    let menu = match about {
        About::Tab(id) => tab_menu(s, t, *id)?,
        About::Group(id) => group_menu(s, t, *id),
        About::Space => space_menu(s, t),
    };
    let menu = menu
        .build()
        .label("Tab menu")
        .modal_tx(true, on(close))
        .anchored_rect_fit([at[0], at[1], 1.0, 1.0], Side::Bottom, Align::Start, 2.0);
    Some(menu)
}

/// "Close tab", or "Close 3 tabs" when several are selected.
fn many(one: &str, count: usize) -> String {
    if count < 2 {
        return one.to_string();
    }
    match one.strip_suffix(" tab") {
        Some(verb) => format!("{verb} {count} tabs"),
        None => one.replacen("tab", &format!("{count} tabs"), 1),
    }
}

fn tab_menu<'t>(s: &State, t: &'t ThemeTokens, id: TabId) -> Option<Menu<'t>> {
    let tab = s.browser.tab(id)?;
    let ids = s.picked_with(id);
    let count = ids.len();
    let all = s.browser.tabs.len();
    let item = |action: &str| Item::action(s, action);
    let named = |action: &str, name: &str| item(action).name(many(name, count));
    let any = |test: &dyn Fn(&solene_core::TabState) -> bool| {
        ids.iter().filter_map(|id| s.browser.tab(*id)).any(test)
    };
    let with = |run: fn(&mut State, Vec<TabId>, &mut Tx)| {
        let ids = ids.clone();
        pick(move |s, tx| run(s, ids.clone(), tx))
    };
    let (pinned, muted) = (tab.pinned, tab.muted);
    let mut menu = Menu::new(t, KEY)
        .item(
            Item::new(
                "menu-tab-new-here",
                if s.config.layout.tabs == solene_core::TabsLayout::Horizontal {
                    "New tab to the right"
                } else {
                    "New tab below"
                },
            )
            .icon(&icons::PLUS),
            pick(move |s, tx| s.open_tab_after(id, tx)),
        )
        .line()
        .item(
            named("tab.duplicate", "Duplicate tab").icon(&icons::COPY),
            with(|s, ids, _| s.duplicate_tabs(&ids)),
        )
        .item(
            named("tab.pin", if pinned { "Unpin tab" } else { "Pin tab" }).icon(if pinned {
                &icons::PIN_OFF
            } else {
                &icons::PIN
            }),
            with(|s, ids, _| s.toggle_pins(&ids)),
        )
        .item(
            named("tab.mute", if muted { "Unmute tab" } else { "Mute tab" }).icon(if muted {
                &icons::VOLUME_2
            } else {
                &icons::VOLUME_X
            }),
            with(|s, ids, _| s.toggle_mutes(&ids)),
        );
    let can_sleep = any(&|tab| tab.view.is_some()) && s.browser.tabs.len() > count;
    menu = menu.item(
        named("tab.sleep", "Put tab to sleep")
            .icon(&icons::MOON)
            .enabled(can_sleep),
        with(|s, ids, tx| s.sleep_tabs(&ids, tx)),
    );
    if count < 3 && all > 1 {
        let split = s.split_partner(id).is_some();
        menu = menu.item(
            Item::new(
                "menu-tab-split",
                if split {
                    "Close split view"
                } else {
                    "Open in split view"
                },
            )
            .icon(&icons::COLUMNS_2),
            with(|s, ids, tx| s.split_tabs(&ids, tx)),
        );
    }
    if !s.private_window {
        menu = menu.item(
            Item::new("menu-tab-bookmark", many("Bookmark tab", count))
                .icon(&icons::STAR)
                .enabled(any(&|tab| is_http_or_https(&tab.url))),
            with(|s, ids, _| s.bookmark_tabs(&ids)),
        );
    }
    menu = menu.line();
    let here = tab.group;
    let others: Vec<_> = s
        .groups_here()
        .into_iter()
        .filter(|group| Some(group.id) != here)
        .collect();
    menu = menu.item(
        item("tab.group")
            .name(if count > 1 {
                "Group these tabs"
            } else {
                "Add to a new group"
            })
            .icon(&icons::FOLDER_PLUS),
        with(|s, ids, tx| s.group_tabs_together(&ids, tx)),
    );
    for group in others.iter().take(5) {
        let (gid, ids) = (group.id, ids.clone());
        menu = menu.item(
            Item::new(
                format!("menu-tab-to-group-{gid}"),
                format!("Add to {}", groups::name(group)),
            )
            .icon(&icons::FOLDER),
            pick(move |s, _| s.add_to_group(&ids, gid)),
        );
    }
    if here.is_some() {
        menu = menu.item(
            Item::new("menu-tab-ungroup", "Remove from group").icon(&icons::FOLDER_OPEN),
            with(|s, ids, _| s.leave_group(&ids)),
        );
    }
    menu = menu.line().item(
        named("tab.to_window", "Move tab to a new window")
            .icon(&icons::APP_WINDOW)
            .enabled(count < all),
        with(|s, ids, _| s.tabs_to_window(&ids)),
    );
    for (key, title) in s.other_windows.iter().take(5) {
        let (window, tabs) = (key.clone(), ids.clone());
        let title = if title.is_empty() { "New tab" } else { title };
        menu = menu.item(
            Item::new(
                format!("menu-tab-to-{key}"),
                format!("Move to the window with \u{201c}{title}\u{201d}"),
            )
            .icon(&icons::EXTERNAL_LINK)
            .enabled(count < all),
            pick(move |s, _| {
                s.ask(Ask::MoveTabs {
                    tabs: tabs.clone(),
                    window: window.clone(),
                });
            }),
        );
    }
    let below = s.tabs_below(id).len();
    let name = s.below_label();
    menu = menu
        .line()
        .item(
            named("tab.close", "Close tab").icon(&icons::X),
            with(|s, ids, tx| s.close_tabs(&ids, tx)),
        )
        .item(
            item("tab.close_others")
                .icon(&BLANK)
                .enabled(!s.other_tabs(&ids).is_empty()),
            with(|s, ids, tx| {
                let others = s.other_tabs(&ids);
                s.close_tabs(&others, tx);
            }),
        )
        .item(
            item("tab.close_below")
                .name(name)
                .icon(&BLANK)
                .enabled(below > 0),
            pick(move |s, tx| {
                let below = s.tabs_below(id);
                s.close_tabs(&below, tx);
            }),
        );
    Some(menu)
}

fn group_menu<'t>(s: &State, t: &'t ThemeTokens, id: i64) -> Menu<'t> {
    let group = s.groups_here().into_iter().find(|group| group.id == id);
    let current = group.map_or(String::new(), |group| group.colour);
    let mut swatches = rune::row()
        .key("group-colours")
        .role("radiogroup")
        .label("Colour")
        .h(36.0)
        .px(ui::sp(t, 6.0))
        .gap(4.0)
        .center_y()
        .focus_group();
    for (name, label, _) in groups::COLOURS {
        let chosen = name == current;
        let ink = groups::colour(t, name);
        let mut dot = rune::el()
            .size(16.0, 16.0)
            .center()
            .radius(ui::radius(t, 8.0))
            .fill(ink);
        if chosen {
            dot = dot.child(ui::glyph(&icons::CHECK, 11.0, t.raised));
        }
        let cell = rune::el()
            .key(format!("group-colour-{name}"))
            .role("radio")
            .label(label)
            .checked(chosen)
            .size(28.0, 28.0)
            .center();
        let cell = ui::pressable(
            t,
            ui::rounded(t, cell, ui::item_radius(t)),
            rune::Color::TRANSPARENT,
            true,
        )
        .on_press(on(move |s, tx| {
            s.change_group(id, |group| group.colour = name.to_string());
            tx.motion(s.motion().quick());
        }))
        .child(dot);
        swatches = swatches.child(ui::tooltip(t, cell, label.to_string(), None, Side::Top));
    }
    Menu::new(t, KEY)
        .custom(swatches)
        .line()
        .item(
            Item::new("menu-group-rename", "Rename group").icon(&icons::PENCIL),
            pick(move |s, tx| s.rename_group(id, tx)),
        )
        .item(
            Item::new("menu-group-new-tab", "New tab in group").icon(&icons::PLUS),
            pick(move |s, tx| {
                if let Some(last) = s.group_tabs(id).last().copied() {
                    s.change_group(id, |group| group.collapsed = false);
                    s.open_tab_after(last, tx);
                }
            }),
        )
        .item(
            Item::new("menu-group-window", "Move group to a new window")
                .icon(&icons::APP_WINDOW)
                .enabled(s.group_tabs(id).len() < s.browser.tabs.len()),
            pick(move |s, _| {
                let tabs = s.group_tabs(id);
                s.tabs_to_window(&tabs);
            }),
        )
        .line()
        .item(
            Item::new("menu-group-ungroup", "Ungroup").icon(&icons::FOLDER_OPEN),
            pick(move |s, _| {
                let tabs = s.group_tabs(id);
                s.leave_group(&tabs);
            }),
        )
        .item(
            Item::new("menu-group-close", "Close group").icon(&icons::X),
            pick(move |s, tx| {
                let tabs = s.group_tabs(id);
                s.close_tabs(&tabs, tx);
            }),
        )
}

fn space_menu<'t>(s: &State, t: &'t ThemeTokens) -> Menu<'t> {
    let run = |action: &'static str| {
        pick(move |s: &mut State, tx: &mut Tx| {
            crate::state::run_action(s, action, None, tx);
        })
    };
    let last = s.store.closed().list().into_iter().next();
    let horizontal = s.config.layout.tabs == solene_core::TabsLayout::Horizontal;
    let mut menu = Menu::new(t, KEY)
        .item(
            Item::action(s, "tab.new").icon(&icons::PLUS),
            run("tab.new"),
        )
        .item(
            Item::action(s, "tab.reopen")
                .icon(&icons::UNDO_2)
                .enabled(last.is_some()),
            run("tab.reopen"),
        )
        .item(
            Item::action(s, "window.new").icon(&icons::APP_WINDOW),
            run("window.new"),
        )
        .line();
    if !horizontal {
        menu = menu.item(
            Item::action(s, "sidebar.toggle").icon(&icons::PANEL_LEFT),
            run("sidebar.toggle"),
        );
    }
    let (name, icon) = if horizontal {
        ("Tabs in the sidebar", &icons::PANEL_LEFT)
    } else {
        ("Tabs on top", &icons::PANEL_TOP)
    };
    menu.item(
        Item::new("menu-tabs-layout", name).icon(icon),
        pick(|s, _| s.switch_tabs_layout()),
    )
}
