//! The sidebar and the tab bar: order, groups, selection, previews and sleep.

mod drag;
mod groups;
mod layout;
mod menu;
mod ops;
mod order;
mod pick;
mod preview;
mod rename;
mod row;
mod scenes;
mod sleep;
mod strip;
mod switcher;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use rune::{Cx, El, Pixels, TextEdit, Tx};
use solene_core::TabId;
use solene_engine::EngineEvent;

use crate::shell::Shell;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Tone};
pub(crate) use order::tidy;
pub(crate) use scenes::SCENES;
pub(crate) use sleep::now;
pub(crate) use strip::{TAB_BAR_HEIGHT, sidebar, tab_bar};
pub(crate) use switcher::{modifiers, switch_key};

#[derive(Default)]
pub(crate) struct Ui {
    /// Tabs selected together, the active one among them. Empty for one.
    picked: BTreeSet<TabId>,
    /// Where a selection with Shift starts.
    anchor: Option<TabId>,
    /// Tabs of this window that are being dragged, and where they would land.
    held: Option<drag::Held>,
    hole: Option<layout::Hole>,
    /// Where tabs of another window would land.
    guest: Option<layout::Hole>,
    /// The last tabs went to another window.
    emptied: bool,
    menu: Option<menu::Open>,
    question: Option<Question>,
    renaming: Option<i64>,
    name: TextEdit,
    /// The tab that the preview card is about.
    preview: Option<TabId>,
    latest: Option<preview::Latest>,
    due: preview::Due,
    pictures: HashMap<TabId, Pixels>,
    switching: Option<switcher::Switching>,
    /// The last tab that a page opened, and that page's tab.
    opened: Option<(TabId, TabId)>,
    /// The tab that the list was scrolled to.
    revealed: Option<TabId>,
    /// Width of the sidebar while the grip is held.
    pub(crate) live_width: Option<f32>,
    scroll: Rc<Cell<f32>>,
    bar_width: Cell<f32>,
    /// When to look for tabs that can sleep, in poll time.
    sleep_check: f64,
}

impl Ui {
    /// Something is going on in the list, so it can't slide away now.
    pub(crate) fn busy(&self) -> bool {
        self.held.is_some()
            || self.guest.is_some()
            || self.menu.is_some()
            || self.renaming.is_some()
            || self.live_width.is_some()
    }
}

/// What is asked before several tabs go.
enum Question {
    Tabs(Vec<TabId>),
    Window,
}

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    ops::action(s, action, tx)
}

pub(crate) fn event(_s: &mut State, _event: &EngineEvent) -> bool {
    false
}

pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let active = s.browser.active_tab_id();
    if s.parts.tabs.revealed != active {
        s.parts.tabs.revealed = active;
        s.parts.tabs.opened = None;
        s.keep_picture();
        if let Some(id) = active {
            tx.scroll_into_view(row::key(id));
        }
    }
    s.poll_picture(t, tx);
    let switched = switcher::poll(s, tx);
    sleep::poll(s, t, tx) || switched
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> Vec<El> {
    let layers = [
        drag::ghost(s, t, cx),
        preview::overlay(s, t),
        switcher::overlay(s, t, cx.window_size()),
        menu::overlay(s, t),
        question(s, t),
    ];
    layers.into_iter().flatten().collect()
}

fn question(s: &State, t: &ThemeTokens) -> Option<El> {
    let question = s.parts.tabs.question.as_ref()?;
    let (count, title) = match question {
        Question::Tabs(ids) => (ids.len(), format!("Close {} tabs?", ids.len())),
        Question::Window => (s.browser.tabs.len(), "Close this window?".to_string()),
    };
    let text = match question {
        Question::Tabs(_) => "You can bring them back with Reopen closed tab.".to_string(),
        Question::Window => format!("It has {count} open tabs."),
    };
    let cancel = |s: &mut State, tx: &mut Tx| {
        s.parts.tabs.question = None;
        tx.motion(s.motion().quick());
    };
    let go = |s: &mut State, tx: &mut Tx| match s.parts.tabs.question.take() {
        Some(Question::Tabs(ids)) => s.close_tabs_now(&ids, tx),
        Some(Question::Window) => tx.close_window(),
        None => {}
    };
    let verb = match question {
        Question::Tabs(_) => "Close tabs",
        Question::Window => "Close window",
    };
    Some(ui::dialog(
        t,
        "tabs-question",
        title,
        400.0,
        ui::dialog_text(t, text),
        [
            ui::button(t, "tabs-question-cancel", "Cancel", Tone::Normal, cancel),
            ui::button(t, "tabs-question-close", verb, Tone::Primary, go),
        ],
        cancel,
    ))
}
