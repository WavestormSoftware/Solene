//! One field that finds everything Solene can do or knows: actions, open
//! tabs, settings, bookmarks and history.

use rune::{
    AutoComplete, Color, El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Transition, Tx, col, el,
    row, text_input,
};
use solene_core::actions::{ACTIONS, ActionSpec};
use solene_core::settings::{SETTINGS, Setting};
use solene_core::{TabId, TabState};

use crate::icons;
use crate::shell::{edit, on, on_key};
use crate::state::{State, host_of_url, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, Mark, REGULAR, size, sp};

const INPUT: &str = "palette-input";
const LIST: &str = "palette-list";
const ROW: f32 = 40.0;
const WIDE: f32 = 640.0;

#[derive(Default)]
pub(super) struct Ui {
    open: bool,
    /// Only open tabs, for "Search open tabs".
    tabs: bool,
    query: TextEdit,
    chosen: usize,
    /// Where the keyboard goes back to.
    before: Option<String>,
    found: Vec<Group>,
}

struct Group {
    name: &'static str,
    items: Vec<Item>,
}

struct Item {
    title: String,
    note: String,
    go: Go,
}

#[derive(Clone)]
enum Go {
    Action(&'static str),
    Tab(TabId),
    Setting(&'static Setting),
    Page(String),
}

pub(crate) fn is_open(s: &State) -> bool {
    s.parts.extras.palette.open
}

pub(super) fn open(s: &mut State, tabs: bool, tx: &mut Tx) {
    if is_open(s) {
        return close(s, tx);
    }
    s.menu = None;
    s.close_popover(tx);
    s.close_suggestions();
    s.address_focused = false;
    let before = tx.focused().map(|key| key.to_string());
    s.parts.extras.palette = Ui {
        open: true,
        tabs,
        before,
        ..Ui::default()
    };
    find(s);
    tx.focus(INPUT, true);
    tx.motion(s.motion().quick());
}

fn close(s: &mut State, tx: &mut Tx) {
    let old = std::mem::take(&mut s.parts.extras.palette);
    let back = old.before.unwrap_or_else(|| "page-surface".into());
    tx.focus(back, false);
    tx.motion(s.motion().quick());
}

/// How well a text answers the words: at its start, at the start of a word, or
/// somewhere. `None` when a word is missing.
fn score(words: &[&str], title: &str, more: &str) -> Option<u32> {
    let (title, more) = (title.to_lowercase(), more.to_lowercase());
    let mut sum = 0;
    for word in words {
        let starts = |text: &str| {
            text.split(|letter: char| !letter.is_alphanumeric())
                .any(|part| part.starts_with(word))
        };
        sum += if title.starts_with(word) {
            8
        } else if starts(&title) {
            6
        } else if title.contains(word) {
            3
        } else if starts(&more) {
            2
        } else if more.contains(word) {
            1
        } else {
            return None;
        };
    }
    Some(sum)
}

fn usable(action: &ActionSpec) -> bool {
    action.listed() && action.id != "palette.open" && crate::parts::toolbar::is_ready(action.id)
}

fn find(s: &mut State) {
    let query = s.parts.extras.palette.query.text.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let found = if s.parts.extras.palette.tabs {
        vec![Group {
            name: "Open tabs",
            items: tabs(s, &words),
        }]
    } else if words.is_empty() {
        everything()
    } else {
        search(s, &query, &words)
    };
    s.parts.extras.palette.found = found;
    s.parts.extras.palette.chosen = 0;
}

fn act(action: &ActionSpec) -> Item {
    Item {
        title: action.label.to_string(),
        note: String::new(),
        go: Go::Action(action.id),
    }
}

/// Without a question: all there is to do, in the order of the list.
fn everything() -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for action in ACTIONS.iter().filter(|action| usable(action)) {
        match groups.iter_mut().find(|group| group.name == action.group) {
            Some(group) => group.items.push(act(action)),
            None => groups.push(Group {
                name: action.group,
                items: vec![act(action)],
            }),
        }
    }
    groups
}

fn tab_item(words: &[&str], tab: &TabState) -> Option<(u32, Item)> {
    let score = score(words, &tab.title, &tab.url)?;
    let item = Item {
        title: tab.title.clone(),
        note: host_of_url(&tab.url),
        go: Go::Tab(tab.id),
    };
    Some((score, item))
}

fn tabs(s: &State, words: &[&str]) -> Vec<Item> {
    let open = s.browser.tabs.iter();
    let mut found: Vec<_> = open.filter_map(|tab| tab_item(words, tab)).collect();
    found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    found.into_iter().map(|(_, item)| item).collect()
}

fn search(s: &State, query: &str, words: &[&str]) -> Vec<Group> {
    let mut all: Vec<(u32, Group)> = Vec::new();
    let mut add = |name, most: usize, mut items: Vec<(u32, Item)>| {
        items.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        if let Some((best, _)) = items.first() {
            let best = *best;
            let items = items.into_iter().take(most).map(|(_, item)| item);
            all.push((
                best,
                Group {
                    name,
                    items: items.collect(),
                },
            ));
        }
    };
    let actions = ACTIONS.iter().filter(|action| usable(action));
    let actions = actions.filter_map(|action| {
        let score = score(words, action.label, action.words)?;
        Some((score, act(action)))
    });
    add("Actions", 8, actions.collect());
    let open = s.browser.tabs.iter().filter_map(|tab| tab_item(words, tab));
    add("Open tabs", 5, open.collect());
    let settings = SETTINGS.iter().filter_map(|setting| {
        let more = format!(
            "{} {} {}",
            setting.group,
            setting.words,
            setting.section.label()
        );
        let score = score(words, setting.label, &more)?;
        Some((
            score,
            Item {
                title: setting.label.to_string(),
                note: setting.section.label().to_string(),
                go: Go::Setting(setting),
            },
        ))
    });
    add("Settings", 5, settings.collect());
    let pages = |found: Vec<(String, String)>| -> Vec<(u32, Item)> {
        let scored = found.into_iter().filter_map(|(title, url)| {
            let score = score(words, &title, &url)?;
            let title = if title.is_empty() { url.clone() } else { title };
            Some((
                score,
                Item {
                    title,
                    note: host_of_url(&url),
                    go: Go::Page(url),
                },
            ))
        });
        scored.collect()
    };
    let marks = s.store.bookmarks().search(query, 5);
    let marks: Vec<(String, String)> = marks
        .into_iter()
        .filter_map(|mark| Some((mark.title, mark.url?)))
        .collect();
    let visited = s.store.history().search(query, 12);
    let visited = visited
        .into_iter()
        .map(|page| (page.title.to_string(), page.url.to_string()))
        .filter(|(_, url)| marks.iter().all(|(_, mark)| mark != url))
        .collect();
    add("Bookmarks", 5, pages(marks));
    add("History", 5, pages(visited));
    all.sort_by_key(|(best, _)| std::cmp::Reverse(*best));
    all.into_iter().map(|(_, group)| group).collect()
}

fn count(s: &State) -> usize {
    let found = &s.parts.extras.palette.found;
    found.iter().map(|group| group.items.len()).sum()
}

fn go(s: &mut State, at: usize, new_tab: bool, tx: &mut Tx) {
    let mut items = s
        .parts
        .extras
        .palette
        .found
        .iter()
        .flat_map(|group| &group.items);
    let Some(go) = items.nth(at).map(|item| item.go.clone()) else {
        return;
    };
    close(s, tx);
    match go {
        Go::Action(action) => {
            run_action(s, action, None, tx);
        }
        Go::Tab(tab) => s.select_tab(tab),
        Go::Setting(setting) => crate::parts::settings::show_setting(s, setting),
        Go::Page(url) if new_tab => s.open_url_in_new_tab(&url),
        Go::Page(url) => s.navigate_active(&url),
    }
}

fn typed(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let count = count(s);
    let ui = &mut s.parts.extras.palette;
    match event.key {
        Key::Escape => close(s, tx),
        Key::Enter => go(s, s.parts.extras.palette.chosen, event.mods.ctrl, tx),
        Key::Down if count > 0 => ui.chosen = (ui.chosen + 1) % count,
        Key::Up if count > 0 => ui.chosen = (ui.chosen + count - 1) % count,
        Key::PageDown if count > 0 => ui.chosen = (ui.chosen + 8).min(count - 1),
        Key::PageUp => ui.chosen = ui.chosen.saturating_sub(8),
        _ => return false,
    }
    if is_open(s) {
        tx.scroll_into_view(row_key(s.parts.extras.palette.chosen));
    }
    true
}

fn row_key(at: usize) -> String {
    format!("palette-item-{at}")
}

fn picture(s: &State, t: &ThemeTokens, item: &Item) -> El {
    let icon = |icon: &'static Icon| ui::glyph(icon, ui::ICON, t.text_secondary);
    let site = |url: &str, icon: Option<rune::Pixels>| {
        let host = host_of_url(url);
        let mark = match &icon {
            Some(icon) => Mark::Picture(icon),
            None => Mark::Letter {
                title: &item.title,
                host: &host,
            },
        };
        ui::favicon(t, mark, 16.0)
    };
    match &item.go {
        Go::Action(_) => icon(&icons::COMMAND),
        Go::Setting(_) => icon(&icons::SETTINGS),
        Go::Page(url) => site(url, s.site_icon(url)),
        Go::Tab(tab) => match s.browser.tab(*tab) {
            Some(tab) => site(&tab.url, s.tab_icon(tab)),
            None => icon(&icons::GLOBE),
        },
    }
}

fn line(s: &State, t: &ThemeTokens, at: usize, item: &Item) -> El {
    let chosen = s.parts.extras.palette.chosen == at;
    let base = row()
        .key(row_key(at))
        .role("option")
        .label(item.title.clone())
        .description(item.note.clone())
        .checked(chosen)
        .w_full()
        .h(ROW)
        .px(sp(t, 12.0))
        .gap(sp(t, 12.0))
        .center_y()
        .fill(if chosen {
            t.control_pressed
        } else {
            Color::TRANSPARENT
        })
        // On the way down, so the field keeps the keyboard.
        .press_on_down()
        .on_press(on(move |s: &mut State, tx: &mut Tx| go(s, at, false, tx)));
    let base = if chosen {
        base
    } else {
        base.hover(t.control_hover)
    };
    let mut line = ui::rounded(t, base, ui::item_radius(t))
        .child(picture(s, t, item))
        .child(
            ui::plain(t, item.title.clone(), size::BODY, MEDIUM, t.text)
                .truncate()
                .shrink()
                .a11y_hidden(),
        );
    if !item.note.is_empty() {
        line = line.child(
            ui::plain(t, item.note.clone(), size::SMALL, REGULAR, t.text_muted)
                .max_w(200.0)
                .truncate()
                .a11y_hidden(),
        );
    }
    let line = line.child(ui::grow());
    match item.go {
        Go::Action(action) => match s.shortcut_label(action) {
            Some(keys) => line.child(ui::keycaps(t, &keys).a11y_hidden()),
            None => line,
        },
        Go::Tab(_) => line.child(
            ui::words(t, "Switch to tab", size::SMALL, MEDIUM, t.text_secondary).a11y_hidden(),
        ),
        _ => line,
    }
}

pub(super) fn view(s: &State, t: &ThemeTokens) -> Option<El> {
    let palette = &s.parts.extras.palette;
    if !palette.open {
        return None;
    }
    let any = count(s) > 0;
    let current = if any {
        row_key(palette.chosen)
    } else {
        LIST.to_string()
    };
    let (name, hint) = if palette.tabs {
        ("Search open tabs", "Find an open tab")
    } else {
        ("Command palette", "Find an action, tab, setting or page")
    };
    let field = row()
        .w_full()
        .h(sp(t, 52.0))
        .px(sp(t, 18.0))
        .gap(sp(t, 12.0))
        .center_y()
        .child(ui::glyph(&icons::SEARCH, ui::ICON, t.text_muted))
        .child(
            text_input(
                &palette.query,
                ui::font(t, size::LARGE, REGULAR).lh(sp(t, 32.0)),
            )
            .key(INPUT)
            .role("combobox")
            .label(name)
            .description("Up and Down choose, Enter opens, Escape closes")
            .single_line()
            .expanded(true)
            .auto_complete(AutoComplete::List)
            .controls(LIST)
            .active_descendant(current)
            .grow(1.0)
            .min_w(0.0)
            .h(sp(t, 32.0))
            .color(t.text)
            .no_focus_ring()
            .placeholder(ui::label(t, hint), t.address_placeholder)
            .on_edit(edit(|s: &mut State| &mut s.parts.extras.palette.query))
            .on_input_change(on(|s: &mut State, _: &mut Tx| find(s)))
            .on_input_key(on_key(typed)),
        );
    let mut list = col()
        .key(LIST)
        .role("listbox")
        .label("Results")
        .w_full()
        .max_h(440.0)
        .px(sp(t, ui::POPOVER_PAD))
        .pb(sp(t, ui::POPOVER_PAD))
        .scroll(ScrollSpec::default());
    let mut at = 0;
    for group in palette.found.iter().filter(|group| !group.items.is_empty()) {
        list = list.child(
            row()
                .key(format!("palette-group-{}", group.name))
                .w_full()
                .px(sp(t, 12.0))
                .pt(sp(t, 12.0))
                .pb(sp(t, 4.0))
                .child(ui::words(t, group.name, size::SMALL, MEDIUM, t.text_muted)),
        );
        for item in &group.items {
            list = list.child(line(s, t, at, item));
            at += 1;
        }
    }
    if !any {
        list = list.child(row().w_full().h(sp(t, 72.0)).center().child(ui::words(
            t,
            "Nothing found",
            size::BODY,
            REGULAR,
            t.text_muted,
        )));
    }
    let panel = ui::popover(
        t,
        "palette",
        col().w_full().child(field).child(ui::rule(t)).child(list),
    )
    .role("dialog")
    .label(name)
    .w_full()
    .max_w(WIDE)
    .modal_tx(true, on(close))
    .transition(Transition::scale(0.98).combined(Transition::opacity()))
    .transition_motion(t.motion.quick(), t.motion.quick());
    Some(
        el().key("palette-place")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .child(
                row()
                    .w_full()
                    .pt(sp(t, 88.0))
                    .px(sp(t, 24.0))
                    .justify_center()
                    .items_start()
                    .child(panel),
            ),
    )
}

pub(super) fn scene(s: &mut State, words: &str) {
    crate::parts::tools::scene_page(s, 77);
    s.parts.extras.palette = Ui {
        open: true,
        query: TextEdit::new(words.to_string()),
        ..Ui::default()
    };
    find(s);
}

#[cfg(test)]
impl Ui {
    pub(super) fn titles(&self) -> Vec<(&'static str, String)> {
        let groups = self.found.iter();
        groups
            .flat_map(|group| {
                group
                    .items
                    .iter()
                    .map(|item| (group.name, item.title.clone()))
            })
            .collect()
    }
    pub(super) fn ask(s: &mut State, words: &str) {
        s.parts.extras.palette.query = TextEdit::new(words.to_string());
        find(s);
    }
}

#[cfg(test)]
mod tests {
    use super::score;

    #[test]
    fn the_start_of_a_word_wins() {
        let at = |title, more| score(&["tab"], title, more);
        assert!(at("Tab below", "") > at("New tab", ""));
        assert!(at("New tab", "") > at("Suitable", ""));
        assert!(at("Suitable", "") > at("Sleep", "tabs"));
        assert_eq!(at("Sleep", "none"), None);
        assert_eq!(score(&["new", "missing"], "New tab", ""), None);
    }
}
