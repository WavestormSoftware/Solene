//! What an address field offers while you type. The toolbar and the start page
//! share it:
//!
//! - [`suggest`] ranks open tabs, bookmarks, history, sums, bangs and searches
//!   for a text. The first row is what Enter does. Keep the rows in your state
//!   and ask again when the text changes, not while drawing.
//! - [`complete`] finishes an address inline.
//! - [`ask_engine`] fetches search suggestions, if the user wants them. Call
//!   [`suggest`] again when `parts::toolbar::event` or your own part sees
//!   `AutocompleteResults`; [`searches`] holds what came in.
//! - [`omnibox_panel`] draws the rows. You place it under your field.
//! - [`open`] goes where a row leads.

use std::time::{SystemTime, UNIX_EPOCH};

use rune::{Color, El, Side, Span, Tx, col, row};
use solene_core::TabId;
use solene_engine::{AutocompleteSource, EngineCommand};
use solene_services::omnibox::{
    self, Completion, Edit, OpenTab, Page, Sources, Suggestion, SuggestionKind, Target,
};

use crate::icons;
use crate::shell::on;
use crate::state::{State, is_solene_scheme};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Mark, sp};

pub(crate) const ROW: f32 = 38.0;
const MOST_ROWS: usize = 8;

/// Where a chosen row opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Here,
    NewTab,
}

fn known_pages(s: &State, text: &str, limit: usize) -> (Vec<Page>, Vec<Page>) {
    // The stores look for words; nobody has `https` in mind when typing it.
    let text = text.trim();
    let bare = ["https://", "http://"]
        .iter()
        .find_map(|scheme| text.strip_prefix(scheme))
        .unwrap_or(text);
    let bookmarks = s
        .store
        .bookmarks()
        .search(bare, limit)
        .into_iter()
        .filter_map(|bookmark| {
            Some(Page {
                url: bookmark.url?,
                title: bookmark.title,
                ..Page::default()
            })
        })
        .collect();
    let history = s
        .store
        .history()
        .search(bare, limit)
        .into_iter()
        .map(|page| Page {
            url: page.url.to_string(),
            title: page.title.to_string(),
            visits: page.visits,
            typed: page.typed,
            last_visit: page.last_visit / 1000,
        })
        .collect();
    (bookmarks, history)
}

/// Rows for `text`, best first. An empty text gives the most used pages.
pub(crate) fn suggest(s: &State, text: &str) -> Vec<Suggestion> {
    let (bookmarks, history) = known_pages(s, text, 60);
    let active = s.browser.active_tab_id();
    let tabs: Vec<OpenTab> = if s.config.on("address.switch_to_tab") {
        s.browser
            .tabs
            .iter()
            .filter(|tab| Some(tab.id) != active && !tab.is_new_tab())
            .map(|tab| OpenTab {
                id: tab.id.get(),
                page: Page {
                    url: tab.url.clone(),
                    title: tab.title.clone(),
                    ..Page::default()
                },
            })
            .collect()
    } else {
        Vec::new()
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    let mut search = s.config.search.clone();
    search.suggestions = wants_searches(s);
    let mut rows = omnibox::rank(
        text,
        &Sources {
            search: &search,
            tabs: &tabs,
            bookmarks: &bookmarks,
            history: &history,
            commands: &[],
            searches: &searches(s),
            now,
            limit: MOST_ROWS,
        },
    );
    if !s.config.on("address.calculator")
        && let Some(first) = rows.first_mut()
        && first.kind == SuggestionKind::Answer
    {
        first.kind = SuggestionKind::Search;
        first.title = std::mem::take(&mut first.subtitle);
        first.subtitle = format!(
            "Search with {}",
            omnibox::search_engine(&search.default).name
        );
    }
    rows
}

/// The rest of the address being typed. Not after removing text: it would come
/// straight back.
pub(crate) fn complete(s: &State, edit: Edit) -> Option<Completion> {
    if !s.config.on("address.inline_completion") {
        return None;
    }
    let (bookmarks, mut pages) = known_pages(s, edit.text, 200);
    pages.extend(bookmarks);
    omnibox::inline_completion(edit, &pages)
}

/// Put the page that the completion leads to first, because Enter opens it.
pub(crate) fn lead_with(rows: &mut Vec<Suggestion>, completion: &Completion) {
    let same = |url: &str| url.trim_end_matches('/') == completion.url.trim_end_matches('/');
    let at = rows
        .iter()
        .position(|row| matches!(&row.target, Target::Url(url) if same(url)));
    let first = match at {
        Some(at) => rows.remove(at),
        None => Suggestion {
            kind: SuggestionKind::Address,
            title: completion.text.trim_end_matches('/').to_string(),
            subtitle: String::new(),
            target: Target::Url(completion.url.clone()),
        },
    };
    rows.insert(0, first);
    rows.truncate(MOST_ROWS);
}

fn wants_searches(s: &State) -> bool {
    s.config.search.suggestions && !s.private_window
}

/// Suggestions from the search engine for the last text that was asked.
pub(crate) fn searches(s: &State) -> Vec<String> {
    if !wants_searches(s) {
        return Vec::new();
    }
    s.find_zoom
        .autocomplete_entries
        .iter()
        .filter(|entry| entry.source == AutocompleteSource::Search)
        .map(|entry| entry.title.clone())
        .collect()
}

/// Ask the search engine what others searched for. Sends nothing unless the
/// user turned it on, and never something that looks like an address.
pub(crate) fn ask_engine(s: &mut State, text: &str) {
    s.sync_search_engine();
    s.find_zoom.autocomplete_entries.clear();
    s.find_zoom.autocomplete_request = None;
    let query = text.trim().to_string();
    let intent = omnibox::classify(&query, &s.config.search);
    if query.is_empty() || !wants_searches(s) || !matches!(intent, omnibox::Intent::Search(_)) {
        return;
    }
    let request_id = s.next_request();
    s.find_zoom.autocomplete_request = Some(request_id);
    s.send_untracked(EngineCommand::AutocompleteQuery {
        request_id,
        query,
        limit: MOST_ROWS as u32,
    });
}

/// Go where a row leads. Focus moves to the page.
pub(crate) fn open(s: &mut State, target: &Target, place: Place, tx: &mut Tx) {
    match target {
        Target::Url(url) => open_url(s, url, place),
        Target::SwitchToTab(id) => {
            let from = s.browser.active_tab();
            let empty = from
                .filter(|tab| tab.is_new_tab() && !tab.navigation.can_go_back)
                .map(|tab| tab.id);
            s.select_tab(TabId::new(*id));
            // The empty tab was only there to type in.
            if let Some(empty) = empty {
                s.close_tab(empty);
            }
        }
        Target::Command(action) => {
            crate::state::run_action(s, action, None, tx);
        }
    }
    tx.focus("page-surface", false);
}

pub(crate) fn open_url(s: &mut State, url: &str, place: Place) {
    if place == Place::NewTab {
        s.new_tab();
    }
    s.navigate_active(url);
}

pub(crate) struct Panel<'a> {
    /// Keys of the rows are `<key>-<index>`.
    pub key: &'a str,
    pub width: f32,
    /// What the user typed; it is bold in the rows.
    pub typed: &'a str,
    pub rows: &'a [Suggestion],
    pub selected: usize,
}

/// The list under an address field. `pick` runs for a pressed row, `forget`
/// for the small cross on a page from the history.
pub(crate) fn omnibox_panel(
    s: &State,
    t: &ThemeTokens,
    panel: Panel,
    pick: impl Fn(&mut State, usize, Place, &mut Tx) + Clone + 'static,
    forget: impl Fn(&mut State, usize, &mut Tx) + Clone + 'static,
) -> El {
    let rows = panel.rows.iter().enumerate().map(|(index, row)| {
        let key = format!("{}-{index}", panel.key);
        suggestion(
            s,
            t,
            key,
            panel.typed,
            row,
            index == panel.selected,
            panel.width < 420.0,
            index,
            pick.clone(),
            forget.clone(),
        )
    });
    let list = col()
        .role("listbox")
        .label("Suggestions")
        .w(panel.width)
        .padding(ui::POPOVER_PAD)
        .children(rows);
    ui::popover(t, panel.key, list).origin(0.5, 0.0)
}

#[allow(clippy::too_many_arguments)]
fn suggestion(
    s: &State,
    t: &ThemeTokens,
    key: String,
    typed: &str,
    item: &Suggestion,
    selected: bool,
    narrow: bool,
    index: usize,
    pick: impl Fn(&mut State, usize, Place, &mut Tx) + Clone + 'static,
    forget: impl Fn(&mut State, usize, &mut Tx) + 'static,
) -> El {
    let url = match &item.target {
        Target::Url(url) => url.as_str(),
        _ => "",
    };
    let tab = match &item.target {
        Target::SwitchToTab(id) => s.browser.tab(TabId::new(*id)),
        _ => None,
    };
    let picture = match item.kind {
        SuggestionKind::Tab => tab.and_then(|tab| s.tab_icon(tab)),
        SuggestionKind::Bookmark | SuggestionKind::History | SuggestionKind::Address => {
            s.site_icon(url)
        }
        _ => None,
    };
    let kind_icon = match item.kind {
        SuggestionKind::Search => &icons::SEARCH,
        SuggestionKind::Answer => &icons::CALCULATOR,
        SuggestionKind::Tab => &icons::PANEL_TOP,
        SuggestionKind::Bookmark => &icons::BOOKMARK,
        SuggestionKind::History => &icons::CLOCK,
        SuggestionKind::Address if is_solene_scheme(url) => super::address::own_page_icon(url),
        SuggestionKind::Address => &icons::GLOBE,
        SuggestionKind::Command => &icons::COMMAND,
    };
    let pictured = picture.is_some();
    let mark = match &picture {
        Some(pixels) => ui::favicon(t, Mark::Picture(pixels), 16.0),
        None => ui::glyph(kind_icon, 16.0, t.text_muted),
    };
    let note = match item.kind {
        // The icon says it is an address.
        SuggestionKind::Address => String::new(),
        SuggestionKind::Tab | SuggestionKind::Bookmark | SuggestionKind::History => {
            if item.title == item.subtitle {
                String::new()
            } else {
                let link = tab.map_or(url, |tab| tab.url.as_str());
                let shown = omnibox::display_url(link);
                format!("{}{}", shown.prefix, shown.host)
            }
        }
        // Only the first search says where it goes.
        SuggestionKind::Search if index > 0 => String::new(),
        _ => item.subtitle.clone(),
    };
    let title = ui::plain(t, item.title.clone(), ui::size::BODY, ui::REGULAR, t.text)
        .spans(matches(&item.title, typed))
        .truncate()
        .min_w(0.0)
        .shrink()
        .a11y_hidden();
    let press = pick.clone();
    let base = row()
        .key(key.clone())
        .role("option")
        .label(item.title.clone())
        .description(match item.kind {
            SuggestionKind::Tab => format!("Switch to tab, {note}"),
            _ => note.clone(),
        })
        .checked(selected)
        .w_full()
        .h(ROW)
        .px(sp(t, 10.0))
        .gap(sp(t, 10.0))
        .center_y()
        .fill(if selected {
            t.control_pressed
        } else {
            Color::TRANSPARENT
        })
        // On the way down, before the field loses focus and closes the list.
        .press_on_down()
        .on_press(on(move |s: &mut State, tx: &mut Tx| {
            press(s, index, Place::Here, tx)
        }))
        .on_middle_press(on(move |s: &mut State, tx: &mut Tx| {
            pick(s, index, Place::NewTab, tx)
        }));
    let base = if selected {
        base
    } else {
        base.hover(t.control_hover)
    };
    let mut line = ui::rounded(t, base, ui::item_radius(t))
        .child(mark)
        .child(title);
    if !note.is_empty() {
        line = line.child(
            ui::plain(t, note, ui::size::SMALL, ui::REGULAR, t.text_muted)
                .max_w(180.0)
                .truncate()
                .shrink_by(if narrow { 1.0 } else { 0.0 })
                .a11y_hidden(),
        );
    }
    line = line.child(ui::grow());
    match item.kind {
        SuggestionKind::Tab => line.child(
            ui::words(
                t,
                "Switch to tab",
                ui::size::SMALL,
                ui::MEDIUM,
                t.text_secondary,
            )
            .a11y_hidden(),
        ),
        SuggestionKind::Bookmark if pictured => {
            line.child(ui::glyph(&icons::BOOKMARK, 14.0, t.text_muted))
        }
        SuggestionKind::History if selected => {
            let mut cross =
                IconButton::new(format!("{key}-forget"), "Remove from history", &icons::X)
                    .small()
                    .side(Side::Left);
            cross.keys = Some("Shift+Delete".to_string());
            line.child(
                cross
                    .build(t, move |s, tx| forget(s, index, tx))
                    .press_on_down()
                    .focusable(false),
            )
        }
        _ => line,
    }
}

/// The typed words in a title, in bold.
fn matches(title: &str, typed: &str) -> Vec<Span> {
    let lower = title.to_lowercase();
    // Lowercasing can move byte positions; then nothing is better than a wrong part.
    if lower.len() != title.len() {
        return Vec::new();
    }
    let typed = typed.to_lowercase();
    let bare = typed
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let mut parts: Vec<(usize, usize)> = bare
        .split_whitespace()
        .filter_map(|word| {
            let starts_word = |at: usize| {
                !lower[..at]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_alphanumeric)
            };
            let found = lower.match_indices(word).map(|(at, _)| at);
            let at = found.clone().find(|at| starts_word(*at)).or(found.min())?;
            Some((at, at + word.len()))
        })
        .filter(|(from, to)| title.is_char_boundary(*from) && title.is_char_boundary(*to))
        .collect();
    parts.sort_unstable();
    parts.dedup_by(|next, kept| {
        let overlaps = next.0 <= kept.1;
        if overlaps {
            kept.1 = kept.1.max(next.1);
        }
        overlaps
    });
    parts
        .into_iter()
        .map(|(from, to)| Span::new(from, to).weight(ui::STRONG))
        .collect()
}
