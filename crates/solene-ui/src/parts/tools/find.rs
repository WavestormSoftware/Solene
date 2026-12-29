//! Find in page: a small bar at the top right of the page. Every tab keeps
//! its own words and its own count.

use std::collections::HashMap;

use rune::{El, Key, KeyEvent, TextEdit, Transition, Tx, row};
use solene_core::{TabId, ViewId};
use solene_engine::{EngineCommand, EngineEvent};

use super::source;
use crate::icons;
use crate::shell::on;
use crate::state::{Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, IconButton, sp};

const INPUT: &str = "find-input";
const WIDTH: f32 = 368.0;
/// Room between the page's edge and what floats over it.
pub(super) const EDGE: f32 = 12.0;

#[derive(Default)]
pub(super) struct Bar {
    edit: TextEdit,
    open: bool,
    /// The match you are at, from 0, and how many there are. The old answer
    /// stays while the engine looks, so the count doesn't flicker.
    answer: Option<(u32, u32)>,
}

#[derive(Default)]
pub(super) struct Find {
    bars: HashMap<TabId, Bar>,
    /// Takes an edit that arrives after its tab closed.
    spare: TextEdit,
}

pub(super) fn bar(s: &State) -> Option<&Bar> {
    let tab = s.browser.active_tab_id()?;
    s.parts.tools.find.bars.get(&tab)
}

pub(super) fn is_open(s: &State) -> bool {
    target(s).is_some() && bar(s).is_some_and(|bar| bar.open)
}

fn bar_mut(s: &mut State) -> Option<&mut Bar> {
    let tab = s.browser.active_tab_id()?;
    Some(s.parts.tools.find.bars.entry(tab).or_default())
}

fn slot(s: &mut State) -> &mut TextEdit {
    let find = &mut s.parts.tools.find;
    match s.browser.active_tab_id() {
        Some(tab) => &mut find.bars.entry(tab).or_default().edit,
        None => &mut find.spare,
    }
}

/// What the bar of the active tab searches.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Page(ViewId),
    Source,
}

fn target(s: &State) -> Option<Target> {
    match super::shown_view(s) {
        Some(view) => Some(Target::Page(view)),
        None => source::is_shown(s).then_some(Target::Source),
    }
}

/// A count that doesn't come from the engine.
pub(super) fn answer(s: &mut State, tab: TabId, answer: Option<(u32, u32)>) {
    if let Some(bar) = s.parts.tools.find.bars.get_mut(&tab) {
        bar.answer = answer.filter(|_| bar.open);
    }
}

pub(super) fn open(s: &mut State, tx: &mut Tx) {
    if target(s).is_none() {
        s.notify(Notice::new("There is no page to search here").icon(&icons::SEARCH));
        return;
    }
    let browser = &s.browser;
    s.parts
        .tools
        .find
        .bars
        .retain(|tab, _| browser.tab(*tab).is_some());
    let Some(bar) = bar_mut(s) else { return };
    let len = bar.edit.text.len();
    bar.edit.set_selection(0, len);
    if !std::mem::replace(&mut bar.open, true) {
        search(s);
        tx.motion(s.motion().standard());
    }
    tx.focus_when_shown(INPUT, false);
}

pub(super) fn close(s: &mut State, tx: &mut Tx) {
    let Some(bar) = bar_mut(s) else { return };
    if !std::mem::take(&mut bar.open) {
        return;
    }
    bar.answer = None;
    match target(s) {
        Some(Target::Page(view_id)) => s.tell(|request_id| EngineCommand::FindEnd {
            request_id,
            view_id,
        }),
        Some(Target::Source) => source::find(s, ""),
        None => {}
    }
    tx.motion(s.motion().quick());
    tx.focus("page-surface", false);
}

/// Ask for the words in the field.
fn search(s: &mut State) {
    let Some(target) = target(s) else { return };
    let Some(bar) = bar_mut(s) else { return };
    let query = bar.edit.text.clone();
    let Target::Page(view_id) = target else {
        return source::find(s, &query);
    };
    if query.trim().is_empty() {
        bar.answer = None;
        s.tell(|request_id| EngineCommand::FindEnd {
            request_id,
            view_id,
        });
    } else {
        s.tell(|request_id| EngineCommand::FindInPage {
            request_id,
            view_id,
            query,
        });
    }
}

pub(super) fn step(s: &mut State, forward: bool, tx: &mut Tx) {
    if !is_open(s) {
        open(s, tx);
        return;
    }
    let empty = bar(s).is_none_or(|bar| bar.edit.text.trim().is_empty());
    let view_id = match target(s).filter(|_| !empty) {
        Some(Target::Page(view_id)) => view_id,
        Some(Target::Source) => return source::step(s, forward),
        None => return,
    };
    s.tell(|request_id| {
        if forward {
            EngineCommand::FindNext {
                request_id,
                view_id,
            }
        } else {
            EngineCommand::FindPrevious {
                request_id,
                view_id,
            }
        }
    });
}

pub(super) fn event(s: &mut State, event: &EngineEvent) -> bool {
    match event {
        EngineEvent::FindInPageResult {
            view_id,
            current_match,
            total_matches,
        } => {
            let Some(tab) = s.tab_for_view(*view_id) else {
                return false;
            };
            let Some(bar) = s.parts.tools.find.bars.get_mut(&tab) else {
                return false;
            };
            // The answer to an ended search is no answer to these words.
            let answer = (bar.open && !bar.edit.text.trim().is_empty())
                .then(|| (*current_match, total_matches.unwrap_or(0)));
            std::mem::replace(&mut bar.answer, answer) != answer
        }
        // The marks went away with the old page.
        EngineEvent::LoadFinished { view_id, .. }
            if target(s) == Some(Target::Page(*view_id)) && is_open(s) =>
        {
            search(s);
            false
        }
        _ => false,
    }
}

fn count(bar: &Bar) -> (String, bool) {
    match bar.answer {
        None => (String::new(), false),
        Some((_, 0)) => ("No matches".to_string(), true),
        Some((at, total)) => (format!("{} of {total}", (at + 1).min(total)), false),
    }
}

fn on_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    match event.key {
        Key::Enter => step(s, !event.mods.shift, tx),
        Key::Escape => close(s, tx),
        _ => return false,
    }
    true
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    let bar = bar(s).filter(|_| is_open(s))?;
    let [x, mut y, w, _] = super::area(s);
    if target(s) == Some(Target::Source) {
        // Below the buttons of the source page.
        y += source::BAR;
    }
    let width = WIDTH.min(w - 2.0 * EDGE).max(220.0);
    let (text, none) = count(bar);
    let shown = ui::number(
        t,
        text.clone(),
        ui::size::SMALL,
        ui::REGULAR,
        if none { t.danger } else { t.text_muted },
    )
    .key("find-count")
    .role("status")
    .label(text)
    .px(sp(t, 8.0));
    let field = Field::new(INPUT, "Find in page", &bar.edit)
        .hint("Find in page")
        .build_trail(t, shown, slot, |s, _| search(s), on_key);
    let any = bar.answer.is_some_and(|(_, total)| total > 0);
    let previous = IconButton::new("find-prev", "Previous match", &icons::CHEVRON_UP)
        .action(s, "find.prev")
        .enabled(any)
        .small()
        .build(t, |s, tx| step(s, false, tx));
    let next = IconButton::new("find-next", "Next match", &icons::CHEVRON_DOWN)
        .action(s, "find.next")
        .enabled(any)
        .small()
        .build(t, |s, tx| step(s, true, tx));
    let shut = IconButton::new("find-close", "Close", &icons::X)
        .small()
        .build(t, close);
    let row = row()
        .role("search")
        .label("Find in page")
        .w(width)
        .padding(ui::POPOVER_PAD)
        .gap(sp(t, 2.0))
        .center_y()
        .child(field.grow(1.0).min_w(0.0))
        .child(rune::el().w(sp(t, 4.0)))
        .child(previous)
        .child(next)
        .child(shut)
        .on_escape(on(close));
    Some(
        ui::popover(t, "find-bar", row)
            .absolute(x + w - width - EDGE, y + EDGE)
            .transition(Transition::offset(0.0, -16.0).combined(Transition::opacity())),
    )
}

pub(super) fn scene(s: &mut State, words: &str, answer: Option<(u32, u32)>) {
    super::scene_page(s, 11);
    show(s, words, answer);
}

pub(super) fn show(s: &mut State, words: &str, answer: Option<(u32, u32)>) {
    let Some(bar) = bar_mut(s) else { return };
    bar.edit = TextEdit::new(words);
    bar.open = true;
    bar.answer = answer;
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn found(rt: &mut Rt, view: u64, at: u32, total: Option<u32>) {
        rt.tell(EngineEvent::FindInPageResult {
            view_id: ViewId::new(view),
            current_match: at,
            total_matches: total,
        });
    }

    #[test]
    fn typing_enter_and_escape_drive_the_engine() {
        let mut rt = Rt::with_page(7);
        rt.act("find.open");
        assert_eq!(rt.focused(), Some(INPUT.to_string()));
        assert!(rt.labels("find-input").contains("Find in page"));
        rt.take();

        rt.typed("ab");
        assert!(matches!(rt.take().as_slice(), [
            EngineCommand::FindInPage { query: a, .. },
            EngineCommand::FindInPage { view_id, query: b, .. },
        ] if a == "a" && b == "ab" && *view_id == ViewId::new(7)));

        found(&mut rt, 7, 0, Some(3));
        assert!(rt.labels("find-count").contains("1 of 3"));
        rt.press(Key::Enter);
        assert!(matches!(
            rt.take().as_slice(),
            [EngineCommand::FindNext { .. }]
        ));
        rt.press_shift(Key::Enter);
        assert!(matches!(
            rt.take().as_slice(),
            [EngineCommand::FindPrevious { .. }]
        ));
        rt.click("find-next");
        assert!(matches!(
            rt.take().as_slice(),
            [EngineCommand::FindNext { .. }]
        ));

        rt.click("find-input");
        rt.press(Key::Escape);
        assert!(!rt.shows("find-bar"));
        assert!(matches!(
            rt.take().as_slice(),
            [EngineCommand::FindEnd { view_id, .. }] if *view_id == ViewId::new(7)
        ));
        assert_eq!(rt.focused(), Some("page-surface".to_string()));

        // The words are still there, and are looked for again.
        rt.act("find.next");
        assert!(rt.shows("find-bar"));
        assert!(matches!(
            rt.take().as_slice(),
            [EngineCommand::FindInPage { query, .. }] if query == "ab"
        ));
    }

    #[test]
    fn counts_belong_to_their_own_tab() {
        let mut rt = Rt::with_page(7);
        rt.act("find.open");
        rt.typed("a");
        found(&mut rt, 9, 1, Some(4));
        assert_eq!(rt.labels("find-count"), "");
        found(&mut rt, 7, 2, Some(3));
        assert!(rt.labels("find-count").contains("3 of 3"));
        found(&mut rt, 7, 0, None);
        assert!(rt.labels("find-count").contains("No matches"));

        rt.change(|s, _| s.new_tab());
        assert!(!rt.shows("find-bar"));
        rt.change(|s, _| {
            let first = s.browser.tabs[0].id;
            s.select_tab(first);
        });
        assert!(rt.labels("find-count").contains("No matches"));
    }

    #[test]
    fn an_empty_field_ends_the_search_and_a_new_page_repeats_it() {
        let mut rt = Rt::with_page(7);
        rt.act("find.open");
        rt.typed("a");
        rt.take();
        rt.tell(EngineEvent::LoadFinished {
            view_id: ViewId::new(7),
            url: "https://example.com/next".into(),
        });
        assert!(
            rt.take().iter().any(
                |sent| matches!(sent, EngineCommand::FindInPage { query, .. } if query == "a")
            )
        );
        found(&mut rt, 7, 0, Some(1));
        rt.press(Key::Backspace);
        assert!(matches!(
            rt.take().as_slice(),
            [EngineCommand::FindEnd { .. }]
        ));
        assert_eq!(rt.labels("find-count"), "");
    }

    #[test]
    fn a_page_of_solene_says_that_there_is_nothing_to_search() {
        let mut rt = Rt::new();
        rt.act("find.open");
        assert!(!rt.shows("find-bar"));
        assert_eq!(rt.notices(), ["There is no page to search here"]);
    }
}
