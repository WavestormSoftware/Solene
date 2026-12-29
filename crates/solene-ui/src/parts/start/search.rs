//! The search field on the start page: what it knows, and what keys and rows
//! do. The ranking is `solene_services::omnibox`, the same as the address
//! bar's; this file is the only glue between the two.

use rune::{Key, KeyEvent, TextEdit, Tx};
use solene_core::{TabId, actions::ACTIONS};
use solene_engine::{AutocompleteSource, EngineCommand, EngineEvent};
use solene_services::omnibox::{
    Command, Edit, OpenTab, Page, Sources, Suggestion, SuggestionKind, Target, classify,
    display_url, inline_completion, rank,
};

use crate::state::State;

pub(crate) const FIELD: &str = "start-search";
const LIMIT: usize = 8;

#[derive(Default)]
pub(crate) struct Search {
    pub edit: TextEdit,
    /// What the user typed, without the completed rest.
    typed: String,
    /// Where Enter goes while the completed rest is there.
    completed: Option<String>,
    pub open: bool,
    pub rows: Vec<Suggestion>,
    /// The row chosen with the arrow keys.
    pub picked: Option<usize>,
    /// From the search engine, when the user allowed that.
    searches: Vec<String>,
}

impl Search {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    fn show(&mut self, text: String, selected_from: usize) {
        let end = text.len();
        self.edit.text = text;
        self.edit.set_selection(selected_from.min(end), end);
    }
}

fn page(url: &str, title: &str) -> Page {
    Page {
        url: url.to_string(),
        title: title.to_string(),
        ..Page::default()
    }
}

/// Pages from the history and the bookmarks that fit the text.
fn known(s: &State, query: &str) -> (Vec<Page>, Vec<Page>) {
    let history = s.store.history().search(query, 60);
    let history = history
        .into_iter()
        .map(|entry| Page {
            url: entry.url.to_string(),
            title: entry.title.to_string(),
            visits: entry.visits,
            typed: entry.typed,
            last_visit: entry.last_visit / 1000,
        })
        .collect();
    let bookmarks = if query.is_empty() {
        Vec::new()
    } else {
        s.store.bookmarks().search(query, 30)
    };
    let bookmarks = bookmarks
        .into_iter()
        .filter_map(|entry| Some(page(&entry.url?, &entry.title)))
        .collect();
    (history, bookmarks)
}

/// Fill the list for the typed text.
fn refresh(s: &mut State) {
    let typed = s.parts.start.search.typed.trim().to_string();
    let (history, bookmarks) = known(s, &typed);
    let active = s.browser.active_tab_id();
    let tabs: Vec<OpenTab> = s
        .browser
        .tabs
        .iter()
        .filter(|tab| Some(tab.id) != active && !tab.is_new_tab() && !typed.is_empty())
        .map(|tab| OpenTab {
            id: tab.id.get(),
            page: page(&tab.url, &tab.title),
        })
        .collect();
    let commands: Vec<Command> = ACTIONS
        .iter()
        .filter(|action| action.listed())
        .map(|action| Command {
            id: action.id.to_string(),
            title: action.label.to_string(),
            keywords: action.words.to_string(),
        })
        .collect();
    let search = &s.parts.start.search;
    let mut rows = rank(
        &typed,
        &Sources {
            search: &s.config.search,
            tabs: &tabs,
            bookmarks: &bookmarks,
            history: &history,
            commands: &commands,
            searches: &search.searches,
            now: s.parts.start.watch.now(),
            limit: LIMIT,
        },
    );
    // Enter follows the completed address, so that comes first.
    if let Some(url) = &search.completed {
        rows.retain(|row| row.target != Target::Url(url.clone()));
        rows.insert(
            0,
            Suggestion {
                kind: SuggestionKind::Address,
                title: display_url(url).text(),
                subtitle: "Open address".to_string(),
                target: Target::Url(url.clone()),
            },
        );
        rows.truncate(LIMIT);
    }
    let search = &mut s.parts.start.search;
    search.picked = None;
    search.rows = rows;
}

/// After every edit by the user.
pub(crate) fn typed(s: &mut State) {
    let search = &mut s.parts.start.search;
    let text = search.edit.text.clone();
    let deleted = search.typed.starts_with(&text);
    let cursor_at_end = search.edit.focus == text.len() && search.edit.anchor == text.len();
    search.typed.clone_from(&text);
    search.completed = None;
    search.searches.clear();
    search.open = !text.trim().is_empty();
    if !search.open {
        search.rows.clear();
        search.picked = None;
        return;
    }
    let (mut candidates, bookmarks) = known(s, text.trim());
    candidates.extend(bookmarks);
    let edit = Edit {
        text: &text,
        cursor_at_end,
        deleted,
    };
    if let Some(done) = inline_completion(edit, &candidates) {
        let search = &mut s.parts.start.search;
        search.completed = Some(done.url);
        search.show(done.text, done.selected_from);
    }
    refresh(s);
    if s.config.search.suggestions && !s.private_window {
        ask_engine(s, text);
    }
}

fn ask_engine(s: &mut State, text: String) {
    let _ = s.sync_search_engine();
    let query = text.trim().to_string();
    s.query(
        |request_id| EngineCommand::AutocompleteQuery {
            request_id,
            query,
            limit: LIMIT as u32,
        },
        move |s, event| {
            let EngineEvent::AutocompleteResults { entries, .. } = event else {
                return;
            };
            let search = &mut s.parts.start.search;
            // Too late, or the user is already choosing.
            if search.typed != text || !search.open || search.picked.is_some() {
                return;
            }
            search.searches = entries
                .into_iter()
                .filter(|entry| entry.source == AutocompleteSource::Search)
                .map(|entry| quoted(&entry.title).to_string())
                .collect();
            if !search.searches.is_empty() {
                refresh(s);
            }
        },
    );
}

/// The query in `Search X for “query”`, or the whole text.
fn quoted(title: &str) -> &str {
    title
        .split_once('“')
        .and_then(|(_, rest)| rest.rsplit_once('”'))
        .map_or(title, |(query, _)| query)
}

/// Keys before the field sees them.
pub(crate) fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    match event.key {
        Key::Down => step(s, 1),
        Key::Up => step(s, -1),
        Key::Escape => {
            let search = &mut s.parts.start.search;
            if search.open {
                search.open = false;
                search.picked = None;
                search.completed = None;
                let typed = search.typed.clone();
                search.show(typed, usize::MAX);
                tx.motion(s.motion().quick());
                true
            } else if !search.edit.text.is_empty() {
                search.clear();
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Move through the list and back to the typed text at either end.
fn step(s: &mut State, by: i32) -> bool {
    if !s.parts.start.search.open {
        if s.parts.start.search.typed.is_empty() && s.store.history().is_empty() {
            return false;
        }
        refresh(s);
        let search = &mut s.parts.start.search;
        search.open = !search.rows.is_empty();
        return search.open;
    }
    let search = &mut s.parts.start.search;
    // With an empty field nothing stands for the first row.
    let first_is_typed = !search.typed.is_empty();
    let count = search.rows.len() as i32;
    let from = match search.picked {
        Some(at) => at as i32,
        None if first_is_typed => 0,
        None => -1,
    };
    let lowest = if first_is_typed { 0 } else { -1 };
    let next = match from + by {
        next if next < lowest => count - 1,
        next if next >= count => lowest,
        next => next,
    };
    if next <= 0 && first_is_typed || next < 0 {
        search.picked = None;
        let typed = search.typed.clone();
        search.completed = None;
        search.show(typed, usize::MAX);
        return true;
    }
    let row = &search.rows[next as usize];
    let text = match (&row.target, row.kind) {
        (Target::Url(url), kind) if kind != SuggestionKind::Search => url.clone(),
        _ => row.title.clone(),
    };
    search.picked = Some(next as usize);
    search.show(text, usize::MAX);
    true
}

/// Enter.
pub(crate) fn submit(s: &mut State, tx: &mut Tx) {
    let search = &s.parts.start.search;
    let target = match search.picked.and_then(|at| search.rows.get(at)) {
        Some(row) => row.target.clone(),
        None => match &search.completed {
            Some(url) => Target::Url(url.clone()),
            None if search.typed.trim().is_empty() => return,
            None => Target::Url(classify(&search.typed, &s.config.search).url(&s.config.search)),
        },
    };
    go(s, target, tx);
}

pub(crate) fn pick(s: &mut State, at: usize, tx: &mut Tx) {
    if let Some(row) = s.parts.start.search.rows.get(at) {
        let target = row.target.clone();
        go(s, target, tx);
    }
}

fn go(s: &mut State, target: Target, tx: &mut Tx) {
    s.parts.start.search.clear();
    match target {
        Target::Url(url) => {
            s.navigate_active(&url);
            tx.focus("page-surface", false);
        }
        Target::SwitchToTab(id) => {
            // The empty tab has done its work.
            let blank = s.browser.active_tab_id();
            s.select_tab(TabId::new(id));
            if let Some(blank) = blank {
                s.close_tab(blank);
            }
            tx.focus("page-surface", false);
        }
        Target::Command(id) => {
            crate::state::run_action(s, &id, None, tx);
        }
    }
}

/// The list goes away and the typed text stays.
pub(crate) fn close(s: &mut State, tx: &mut Tx) {
    if std::mem::take(&mut s.parts.start.search.open) {
        tx.motion(s.motion().quick());
    }
}

/// Text typed while something else on the page has the keyboard.
pub(crate) fn type_ahead(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Key::Text(text) = &event.key else {
        return false;
    };
    let mods = event.mods;
    if mods.ctrl || mods.alt || mods.cmd || mods.logo || text.trim().is_empty() {
        return false;
    }
    let search = &mut s.parts.start.search;
    let end = search.edit.text.len();
    search.edit.set_caret(end);
    search.edit.insert(text);
    typed(s);
    tx.focus(FIELD, false);
    true
}
