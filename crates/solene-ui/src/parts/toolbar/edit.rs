//! Typing in the address field.

use rune::{ClipboardContent, Key, KeyEvent, Tx};
use solene_core::Place;
use solene_engine::{EngineCommand, EngineEvent};
use solene_services::extension_url;
use solene_services::omnibox::{self, SuggestionKind, Target};

use super::ADDRESS_MENU;
use super::address::INPUT;
use super::omnibox::{ask_engine, complete, lead_with, open, open_url, suggest};
use crate::icons;
use crate::shell::on_clipboard;
use crate::state::{Notice, State, is_solene_scheme, normalize_address_input};

use super::omnibox::Place as Where;

impl State {
    /// Whether a web page is in front, instead of one of Solene's own.
    pub(crate) fn shows_web(&self) -> bool {
        self.browser
            .active_tab()
            .is_some_and(|tab| !tab.is_new_tab() && !is_solene_scheme(&tab.url))
    }

    pub(crate) fn on_address_typed(&mut self) {
        let text = self.address_edit.text.clone();
        self.menu = None;
        self.selected_suggestion = 0;
        ask_engine(self, &text);
        let at_end = self.address_edit.range() == (text.len(), text.len());
        let edit = omnibox::Edit {
            text: &text,
            // An input method is still building its word.
            cursor_at_end: at_end && self.address_edit.preedit().is_none(),
            deleted: self.parts.toolbar.removing,
        };
        let completion = complete(self, edit);
        self.parts.toolbar.typed = text;
        if let Some(completion) = &completion {
            self.address_edit.text.clone_from(&completion.text);
            let end = completion.text.len();
            self.address_edit
                .set_selection(end, completion.selected_from);
        }
        self.parts.toolbar.completion = completion;
        self.suggestions_open = !self.parts.toolbar.typed.trim().is_empty();
        self.refresh_suggestions();
    }

    /// Rank again for the same text, because the engine answered or a row left.
    pub(crate) fn refresh_suggestions(&mut self) {
        if !self.suggestions_open {
            self.parts.toolbar.rows.clear();
            return;
        }
        let mut rows = suggest(self, &self.parts.toolbar.typed);
        if let Some(completion) = &self.parts.toolbar.completion {
            lead_with(&mut rows, completion);
        }
        self.selected_suggestion = self.selected_suggestion.min(rows.len().saturating_sub(1));
        self.parts.toolbar.rows = rows;
    }

    pub(crate) fn close_suggestions(&mut self) {
        self.suggestions_open = false;
        self.selected_suggestion = 0;
        self.parts.toolbar.rows.clear();
        self.parts.toolbar.completion = None;
        self.find_zoom.autocomplete_entries.clear();
        self.find_zoom.autocomplete_request = None;
    }

    pub(crate) fn on_address_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let ctrl = event.mods.ctrl || event.mods.cmd;
        // Completing after any of these would undo what they did.
        self.parts.toolbar.removing = match event.key {
            Key::Backspace | Key::Delete => true,
            Key::Command(key) => key != 'v',
            _ => false,
        };
        match event.key {
            Key::Down if !event.mods.shift => self.move_suggestion(1),
            Key::Up if !event.mods.shift => self.move_suggestion(-1),
            Key::Delete if event.mods.shift && self.suggestions_open => self.forget_suggestion(tx),
            Key::Escape => {
                self.on_address_escape(tx);
                true
            }
            Key::Enter => {
                let place = if event.mods.alt {
                    Where::NewTab
                } else {
                    Where::Here
                };
                self.submit_address(place, ctrl, tx);
                true
            }
            _ => false,
        }
    }

    /// First closes the list, then brings the address back, then leaves.
    fn on_address_escape(&mut self, tx: &mut Tx) {
        let full = self.full_address_for_active();
        if self.suggestions_open {
            let typed = self.parts.toolbar.typed.clone();
            self.close_suggestions();
            self.set_address(&typed, false);
        } else if self.address_edit.text != full {
            self.set_address(&full, true);
        } else {
            tx.focus("page-surface", false);
        }
    }

    fn set_address(&mut self, text: &str, select: bool) {
        if self.address_edit.text != text {
            self.address_edit.replace_text(text);
        }
        let end = text.len();
        self.address_edit
            .set_selection(if select { 0 } else { end }, end);
    }

    /// Enter. `whole` is Ctrl+Enter: `example` becomes `www.example.com`.
    pub(crate) fn submit_address(&mut self, place: Where, whole: bool, tx: &mut Tx) {
        let text = self.address_edit.text.trim().to_string();
        let row = (self.suggestions_open && !whole)
            .then(|| self.parts.toolbar.rows.get(self.selected_suggestion))
            .flatten()
            .map(|row| row.target.clone());
        let target = row.unwrap_or_else(|| {
            let typed = &self.parts.toolbar.typed;
            let word = if self.suggestions_open { typed } else { &text };
            let url = whole
                .then(|| whole_address(word.trim()))
                .flatten()
                .unwrap_or_else(|| normalize_address_input(&text, &self.config));
            Target::Url(url)
        });
        self.menu = None;
        self.leave_address();
        crate::parts::privacy::typed(self, text);
        open(self, &target, place, tx);
        self.sync_address_text_now();
    }

    pub(crate) fn pick_suggestion(&mut self, index: usize, place: Where, tx: &mut Tx) {
        let Some(row) = self.parts.toolbar.rows.get(index) else {
            return;
        };
        let target = row.target.clone();
        self.menu = None;
        self.leave_address();
        open(self, &target, place, tx);
        self.sync_address_text_now();
    }

    fn leave_address(&mut self) {
        self.close_suggestions();
        self.address_focused = false;
    }

    /// Arrow keys. The field shows where the chosen row leads; the first row
    /// gives back what was typed.
    pub(crate) fn move_suggestion(&mut self, delta: i32) -> bool {
        if !self.suggestions_open {
            self.suggestions_open = true;
            let untouched = self.address_edit.text == self.full_address_for_active();
            self.parts.toolbar.typed = if untouched {
                String::new()
            } else {
                self.address_edit.text.clone()
            };
            self.selected_suggestion = 0;
            self.refresh_suggestions();
            self.suggestions_open = !self.parts.toolbar.rows.is_empty();
            return self.suggestions_open;
        }
        let rows = &self.parts.toolbar.rows;
        if rows.is_empty() {
            return false;
        }
        let next = (self.selected_suggestion as i32 + delta).rem_euclid(rows.len() as i32);
        self.selected_suggestion = next as usize;
        let row = &rows[next as usize];
        let text = match (&row.target, row.kind) {
            _ if next == 0 && !self.parts.toolbar.typed.is_empty() => {
                self.parts.toolbar.typed.clone()
            }
            (_, SuggestionKind::Search) => row.title.clone(),
            (Target::Url(url), _) => url.clone(),
            _ => row.subtitle.clone(),
        };
        self.set_address(&text, false);
        true
    }

    /// Shift+Delete: take the chosen page out of the history.
    pub(crate) fn forget_suggestion(&mut self, _tx: &mut Tx) -> bool {
        let Some(row) = self.parts.toolbar.rows.get(self.selected_suggestion) else {
            return false;
        };
        let (SuggestionKind::History, Target::Url(url)) = (row.kind, &row.target) else {
            return false;
        };
        let url = url.clone();
        self.store.history().delete_url(&url);
        self.tell(|request_id| EngineCommand::HistoryRemove {
            request_id,
            url: url.clone(),
        });
        // The completion may lead to the page that just left.
        self.parts.toolbar.completion = None;
        let typed = self.parts.toolbar.typed.clone();
        self.set_address(&typed, false);
        self.refresh_suggestions();
        true
    }

    // ------------------------------------------------------------ focus

    /// Ctrl+L, Ctrl+K or a click: the whole address, selected.
    pub(crate) fn focus_address(&mut self, tx: &mut Tx) {
        self.reveal_toolbar();
        self.menu = None;
        self.enter_address();
        tx.focus(INPUT, tx.by_keys());
        tx.motion(self.motion().gentle());
    }

    pub(crate) fn enter_address(&mut self) {
        self.close_suggestions();
        self.address_focused = true;
        let full = self.full_address_for_active();
        self.parts.toolbar.typed.clone_from(&full);
        self.set_address(&full, true);
    }

    /// Keyboard focus came to the field or left it.
    pub(crate) fn on_address_focus(&mut self, focused: bool, tx: &mut Tx) {
        // The field keeps its text while its own menu has the focus.
        let in_menu = self.popover.as_deref() == Some(ADDRESS_MENU);
        if focused == self.address_focused || (in_menu && !focused) {
            return;
        }
        if focused {
            self.menu = None;
            self.enter_address();
        } else {
            self.leave_address();
            self.sync_address_text_now();
        }
        // The clock sees the focus move, and what the clock does stays still
        // unless asked.
        tx.animated();
        tx.motion(self.motion().gentle());
        tx.wake_after(std::time::Duration::from_millis(16));
    }

    pub(crate) fn sync_address_after_tab_switch(&mut self) {
        if self.address_focused {
            self.enter_address();
        } else {
            self.sync_address_text_now();
        }
    }

    pub(crate) fn full_address_for_active(&self) -> String {
        self.browser
            .active_tab()
            .filter(|tab| !tab.is_new_tab())
            .map(|tab| extension_url::shown(&tab.url).into_owned())
            .unwrap_or_default()
    }

    pub(crate) fn sync_address_text_now(&mut self) {
        let text = self.full_address_for_active();
        self.set_address(&text, false);
    }

    pub(crate) fn refresh_address_if_idle(&mut self) {
        if !self.address_focused && !self.suggestions_open {
            self.sync_address_text_now();
        }
    }

    // ------------------------------------------------- actions and menu

    pub(super) fn search_the_web(&mut self, tx: &mut Tx) {
        self.focus_address(tx);
        self.set_address("", false);
        self.parts.toolbar.typed.clear();
    }

    pub(super) fn copy_address(&mut self, tx: &mut Tx) {
        if !self.shows_web() {
            return;
        }
        let url = self.full_address_for_active();
        let clean = if self.config.on("privacy.clean_links") {
            omnibox::clean_link(&url)
        } else {
            url
        };
        tx.copy(clean);
        self.notify(Notice::new("Link copied").icon(&icons::LINK));
    }

    pub(super) fn open_address_menu(&mut self, at: (f32, f32), tx: &mut Tx) {
        if !self.address_focused {
            self.focus_address(tx);
        }
        self.close_suggestions();
        self.parts.toolbar.menu_at = at;
        self.popover = Some(ADDRESS_MENU.to_string());
        tx.motion(self.motion().standard());
    }

    pub(super) fn close_address_menu(&mut self, tx: &mut Tx) {
        self.close_popover(tx);
        tx.focus(INPUT, false);
    }

    /// Copy the selected part, and take it out when `cut`.
    pub(super) fn address_menu_edit(&mut self, tx: &mut Tx, cut: bool) {
        tx.copy(self.address_edit.selected().to_string());
        self.close_address_menu(tx);
        if cut {
            self.parts.toolbar.removing = true;
            let (from, to) = self.address_edit.range();
            let mut text = self.address_edit.text.clone();
            text.replace_range(from..to, "");
            self.address_edit.replace_text(text);
            self.address_edit.set_caret(from);
            self.on_address_typed();
        }
    }

    pub(super) fn address_paste(&mut self, tx: &mut Tx, go: bool) {
        self.close_address_menu(tx);
        tx.read_clipboard(on_clipboard(
            move |s: &mut State, content: &ClipboardContent, tx: &mut Tx| {
                let text = content.text().trim().to_string();
                if text.is_empty() {
                    return;
                }
                if go {
                    let url = normalize_address_input(&text, &s.config);
                    s.leave_address();
                    crate::parts::privacy::typed(s, text);
                    open_url(s, &url, Where::Here);
                    s.sync_address_text_now();
                    tx.focus("page-surface", false);
                } else if s.address_focused {
                    s.parts.toolbar.removing = false;
                    s.address_edit.insert_user(&text);
                    s.on_address_typed();
                }
            },
        ));
    }

    // ------------------------------------------- back and forward menus

    pub(super) fn open_places(&mut self, back: bool, tx: &mut Tx) {
        let Some(tab) = self.browser.active_tab() else {
            return;
        };
        let places = if back {
            tab.trail.behind()
        } else {
            tab.trail.ahead()
        };
        let (tab_id, view) = (tab.id, tab.view);
        self.parts.toolbar.places = places;
        let key = if back { "tb-back" } else { "tb-forward" };
        self.popover = Some(key.to_string());
        tx.motion(self.motion().standard());
        let Some(view_id) = view else { return };
        // Only the engine knows the names of the pages in between.
        self.query(
            |request_id| EngineCommand::GetViewHistory {
                request_id,
                view_id,
            },
            move |s, event| {
                let EngineEvent::ViewHistory { entries, .. } = event else {
                    return;
                };
                if s.browser.active_tab_id() != Some(tab_id) {
                    return;
                }
                for place in &mut s.parts.toolbar.places {
                    let entry = place.position.and_then(|at| entries.get(at as usize));
                    if let Some(entry) = entry {
                        place.url.clone_from(&entry.url);
                        place.title.clone_from(&entry.title);
                    }
                }
            },
        );
    }

    pub(super) fn jump_to(&mut self, place: &Place) {
        self.step_trail(|trail| trail.jump(place));
    }
}

/// `example` as `https://www.example.com/`. `None` when it is more than a name.
fn whole_address(word: &str) -> Option<String> {
    let name = !word.is_empty()
        && word
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-');
    name.then(|| format!("https://www.{}.com/", word.to_ascii_lowercase()))
}
