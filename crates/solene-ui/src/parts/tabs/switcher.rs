//! Ctrl+Tab: the tabs in the order they were used, while Ctrl is held.

use std::time::Duration;

use rune::{El, Key, KeyEvent, Mods, SurfaceFit, Tx, col, el, row as line};
use solene_core::TabId;
use solene_services::tabs::{RecentOrder, Switcher};

use super::row;
use crate::shell::{on, on1};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, size};

/// A quick press only switches. Holding on shows the list.
const PATIENCE: f64 = 0.14;
const TILE: f32 = 176.0;
const PICTURE: f32 = 106.0;

pub(super) struct Switching {
    list: Switcher,
    since: f64,
    pub(super) shown: bool,
}

impl State {
    pub(super) fn switch(&mut self, by: isize, tx: &mut Tx) {
        let held = tx.mods().ctrl || tx.mods().cmd;
        if self.config.text("tabs.ctrl_tab") == "order" {
            self.step_tab(by);
            return;
        }
        if self.browser.tabs.len() < 2 {
            return;
        }
        if self.parts.tabs.switching.is_none() {
            self.begin_switch(tx);
        }
        if let Some(switching) = &mut self.parts.tabs.switching {
            let chosen = switching.list.step(by);
            if let (true, Some(id)) = (switching.shown, chosen) {
                tx.scroll_into_view(key(id));
            }
        }
        // From the command list there is no key to let go of.
        if !held {
            self.end_switch(true, tx);
        }
    }

    pub(super) fn begin_switch(&mut self, tx: &mut Tx) {
        let mut tabs: Vec<_> = self.browser.tabs.iter().map(|t| (t.used, t.id)).collect();
        tabs.sort();
        let mut order = RecentOrder::default();
        for (_, id) in tabs {
            order.activated(id);
        }
        if let Some(active) = self.browser.active_tab_id() {
            order.activated(active);
        }
        self.keep_picture();
        self.parts.tabs.preview = None;
        self.parts.tabs.switching = Some(Switching {
            list: order.switcher(),
            since: tx.clock(),
            shown: false,
        });
        tx.wake_after(Duration::from_secs_f64(PATIENCE));
    }

    pub(super) fn end_switch(&mut self, take: bool, tx: &mut Tx) {
        let Some(switching) = self.parts.tabs.switching.take() else {
            return;
        };
        tx.motion(self.motion().quick());
        if let (true, Some(id)) = (take, switching.list.selected())
            && self.browser.tab(id).is_some()
        {
            self.unpick();
            self.select_tab(id);
        }
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(switching) = &mut s.parts.tabs.switching else {
        return false;
    };
    if switching.shown {
        return false;
    }
    let left = switching.since + PATIENCE - tx.clock();
    if left > 0.001 {
        tx.wake_after(Duration::from_secs_f64(left));
        return false;
    }
    switching.shown = true;
    tx.motion(s.motion().quick());
    true
}

/// Ctrl was let go: that is the choice.
pub(crate) fn modifiers(s: &mut State, mods: Mods, tx: &mut Tx) {
    if s.parts.tabs.switching.is_none() || mods.ctrl || mods.cmd {
        tx.live_only();
        return;
    }
    s.end_switch(true, tx);
}

/// Keys while the list is up. Ctrl+Tab itself comes in as an action.
pub(crate) fn switch_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.parts.tabs.switching.is_none() {
        return false;
    }
    match event.key {
        Key::Escape => s.end_switch(false, tx),
        Key::Enter => s.end_switch(true, tx),
        Key::Right | Key::Down => s.switch(1, tx),
        Key::Left | Key::Up => s.switch(-1, tx),
        _ => return false,
    }
    true
}

fn key(id: TabId) -> String {
    format!("switch-{}", id.get())
}

pub(super) fn overlay(s: &State, t: &ThemeTokens, window: (f32, f32)) -> Option<El> {
    let switching = s.parts.tabs.switching.as_ref().filter(|s| s.shown)?;
    let ids = switching.list.tabs();
    let room = ((window.0 - 80.0) / (TILE + 4.0)).floor().max(1.0) as usize;
    let columns = room.min(5).min(ids.len());
    let mut rows = col().gap(4.0).padding(ui::POPOVER_PAD);
    for chunk in ids.chunks(columns) {
        let tiles = chunk.iter().filter_map(|id| tile(s, t, *id, switching));
        rows = rows.child(line().gap(4.0).children(tiles));
    }
    let list = ui::popover(t, "switcher", el().child(rows))
        .role("listbox")
        .label("Recent tabs")
        .max_h((window.1 - 80.0).max(120.0))
        .scroll(rune::ScrollSpec::default());
    Some(
        el().key("switcher-layer")
            .absolute(0.0, 0.0)
            .size(window.0, window.1)
            .center()
            // A press next to it leaves everything as it was.
            .on_press(on(|s, tx| s.end_switch(false, tx)))
            .child(list),
    )
}

fn tile(s: &State, t: &ThemeTokens, id: TabId, switching: &Switching) -> Option<El> {
    let tab = s.browser.tab(id)?;
    let chosen = switching.list.selected() == Some(id);
    let picture = match s.parts.tabs.pictures.get(&id) {
        Some(picture) => el().pixels_fit(picture, SurfaceFit::Fill),
        None => el()
            .center()
            .fill(t.control_hover)
            .child(row::mark(s, t, tab, 28.0)),
    };
    let base = col()
        .key(key(id))
        .role("option")
        .label(row::title(tab))
        .a11y_selected(chosen)
        .w(TILE)
        .padding(6.0)
        .gap(6.0);
    let ground = if chosen {
        t.control_pressed
    } else {
        rune::Color::TRANSPARENT
    };
    let base = ui::pressable(t, ui::rounded(t, base, ui::item_radius(t)), ground, true)
        .hover(ground)
        .on_hover_change(on1(
            move |s: &mut State, inside: bool, tx: &mut Tx| match &mut s.parts.tabs.switching {
                Some(switching) if inside => switching.list.select(id),
                _ => tx.live_only(),
            },
        ))
        .on_press(on(move |s, tx| {
            if let Some(switching) = &mut s.parts.tabs.switching {
                switching.list.select(id);
            }
            s.end_switch(true, tx);
        }))
        .child(
            ui::ring(t, picture.w_full().h(PICTURE))
                .radius(ui::radius(t, (ui::item_radius(t) - 4.0).max(3.0)))
                .a11y_hidden(),
        )
        .child(
            line()
                .w_full()
                .h(22.0)
                .px(2.0)
                .gap(7.0)
                .center_y()
                .child(row::mark(s, t, tab, 14.0))
                .child(
                    ui::plain(t, row::title(tab), size::SMALL, MEDIUM, t.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate_fade()
                        .a11y_hidden(),
                ),
        );
    Some(base)
}
