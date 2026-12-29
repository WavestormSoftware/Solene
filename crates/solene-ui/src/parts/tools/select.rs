//! The list of a `<select>`.

use std::borrow::Cow;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rune::{Color, El, Key, KeyEvent, PointerEvent, ScrollSpec, Tx, col, el, row};
use solene_engine::{SelectItem, SelectRequest};

use super::picker::{self, Answer, KEY, Open as Picker};
use crate::icons;
use crate::shell::{Shell, on, on_key, on1};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, sp};

const ITEM: f32 = 30.0;
const HEADING: f32 = 28.0;
const TALLEST: f32 = 380.0;
const PAGE: isize = 10;
/// Letters typed within this time belong to one word.
const TYPING: Duration = Duration::from_millis(900);

#[derive(Clone)]
enum Row {
    Heading(String),
    Item {
        index: usize,
        label: String,
        grouped: bool,
        selected: bool,
        disabled: bool,
    },
}

pub(super) struct Open {
    rows: Rc<[Row]>,
    /// Ids and labels, by index. Nothing for a disabled item.
    items: Vec<(u32, Option<String>)>,
    at: Option<usize>,
    typed: String,
    typed_at: Option<Instant>,
}

fn key_of(index: usize) -> String {
    format!("pick-{index}")
}

impl Open {
    pub(super) fn new(items: &[SelectItem]) -> Self {
        let mut rows = Vec::with_capacity(items.len());
        let mut group = "";
        for (index, item) in items.iter().enumerate() {
            if item.group != group {
                group = &item.group;
                if !group.is_empty() {
                    rows.push(Row::Heading(group.to_string()));
                }
            }
            rows.push(Row::Item {
                index,
                label: item.label.clone(),
                grouped: !group.is_empty(),
                selected: item.selected,
                disabled: item.disabled,
            });
        }
        let names = items.iter().map(|item| {
            let name = (!item.disabled).then(|| item.label.trim().to_lowercase());
            (item.id, name)
        });
        let mut open = Self {
            rows: rows.into(),
            items: names.collect(),
            at: items
                .iter()
                .position(|item| item.selected && !item.disabled),
            typed: String::new(),
            typed_at: None,
        };
        if open.at.is_none() {
            open.step(1);
        }
        open
    }

    fn enabled(&self, index: usize) -> bool {
        self.items.get(index).is_some_and(|item| item.1.is_some())
    }

    /// Move over the items you can choose, and stop at the ends.
    fn step(&mut self, by: isize) {
        let mut left = by.unsigned_abs();
        let mut index = self.at.map_or(-by.signum().min(0) - 1, |at| at as isize);
        if self.at.is_none() && by < 0 {
            index = self.items.len() as isize;
        }
        while left > 0 {
            index += by.signum();
            if index < 0 || index as usize >= self.items.len() {
                break;
            }
            if self.enabled(index as usize) {
                self.at = Some(index as usize);
                left -= 1;
            }
        }
    }

    fn end(&mut self, last: bool) {
        self.at = None;
        self.step(if last { -1 } else { 1 });
    }

    /// Find the item that starts with what was typed. The same letter again
    /// goes to the next one.
    fn type_text(&mut self, text: &str, now: Instant) {
        if self.typed_at.is_none_or(|at| now - at > TYPING) {
            self.typed.clear();
        }
        self.typed_at = Some(now);
        self.typed.push_str(&text.to_lowercase());
        let mut letters = self.typed.chars();
        let first = letters.next();
        let same = letters.all(|ch| Some(ch) == first);
        let (word, skip) = match first {
            Some(ch) if same => (ch.to_string(), 1),
            _ => (self.typed.clone(), 0),
        };
        let start = self.at.map_or(0, |at| at + skip);
        let count = self.items.len();
        let hit = (0..count).map(|n| (start + n) % count).find(|index| {
            let name = self.items[*index].1.as_ref();
            name.is_some_and(|name| name.starts_with(&word))
        });
        self.at = hit.or(self.at);
    }

    fn typing(&self) -> bool {
        self.typed_at.is_some_and(|at| at.elapsed() < TYPING) && !self.typed.is_empty()
    }

    pub(super) fn reveal(&self, tx: &mut Tx) {
        if let Some(at) = self.at {
            tx.scroll_center_in_instant(KEY, key_of(at));
        }
    }

    pub(super) fn view(&self, t: &ThemeTokens, request: &SelectRequest) -> El {
        let heights = |row: &Row| match row {
            Row::Heading(_) => HEADING,
            Row::Item { .. } => ITEM,
        };
        let height: f32 = self.rows.iter().map(heights).sum();
        let longest = request.items.iter().map(|item| item.label.chars().count());
        let width = (longest.max().unwrap_or(0) as f32 * 7.4 + 64.0).clamp(140.0, 440.0);
        let width = width.max(request.min_width.min(640.0));

        let (rows, tokens, at) = (Rc::clone(&self.rows), Rc::new(t.clone()), self.at);
        let (keys, sizes) = (Rc::clone(&rows), Rc::clone(&rows));
        let list = col()
            .w_full()
            .virtual_rows(
                rows.len(),
                ITEM,
                move |_: &Shell, i| match &keys[i] {
                    Row::Heading(_) => Cow::Owned(format!("pick-heading-{i}")),
                    Row::Item { index, .. } => Cow::Owned(key_of(*index)),
                },
                move |_: &Shell, i| draw(&tokens, &rows[i], i, at),
            )
            .virtual_row_heights(move |_: &Shell, i| heights(&sizes[i]));
        let list = col()
            .key(format!("{KEY}-scroll"))
            .w_full()
            .h(height.min(TALLEST))
            .shrink()
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .scroll_margin(4.0)
            .child(list);
        let mut body = col()
            .key(KEY)
            .role("listbox")
            .label("Options")
            .w(width)
            .padding(ui::POPOVER_PAD)
            .focusable(true)
            .no_focus_ring()
            .on_key(on_key(key));
        if let Some(at) = self.at {
            body = body.active_descendant(key_of(at));
        }
        if self.items.is_empty() {
            let note = ui::words(
                t,
                "Nothing to choose",
                ui::size::BODY,
                ui::REGULAR,
                t.text_muted,
            );
            return col().child(body.child(row().h(ITEM).px(10.0).center_y().child(note)));
        }
        col()
            .shrink()
            .min_h(0.0)
            .child(body.shrink().min_h(0.0).child(list))
    }
}

fn draw(t: &ThemeTokens, row_data: &Row, i: usize, at: Option<usize>) -> El {
    match row_data {
        Row::Heading(name) => row()
            .key(format!("pick-heading-{i}"))
            .w_full()
            .h(HEADING)
            .px(sp(t, 10.0))
            .pt(4.0)
            .center_y()
            .child(ui::plain(t, name.clone(), ui::size::TINY, ui::STRONG, t.text_muted).truncate()),
        Row::Item {
            index,
            label,
            grouped,
            selected,
            disabled,
        } => {
            let index = *index;
            let mark = if *selected {
                ui::glyph(&icons::CHECK, 14.0, t.accent)
            } else {
                el().size(14.0, 14.0)
            };
            let fill = if at == Some(index) {
                t.control_pressed
            } else {
                Color::TRANSPARENT
            };
            let base = row()
                .key(key_of(index))
                .role("option")
                .label(label.clone())
                .checked(*selected)
                .disabled(*disabled)
                .w_full()
                .h(ITEM)
                .pl(sp(t, if *grouped { 16.0 } else { 8.0 }))
                .pr(sp(t, 10.0))
                .gap(sp(t, 8.0))
                .center_y()
                .fill(fill)
                .child(mark)
                .child(
                    ui::plain(t, label.clone(), ui::size::BODY, ui::MEDIUM, t.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate()
                        .a11y_hidden(),
                );
            let base = ui::rounded(t, base, ui::item_radius(t));
            if *disabled {
                return base.opacity(0.4);
            }
            base.on_press(on(move |s: &mut State, tx: &mut Tx| choose(s, index, tx)))
                .on_pointer_move_local(on1(move |s: &mut State, _: PointerEvent, _: &mut Tx| {
                    if let Some((_, Picker::Select(open))) = picker::open_mut(s) {
                        open.at = Some(index);
                    }
                }))
        }
    }
}

fn choose(s: &mut State, index: usize, tx: &mut Tx) {
    let Some((_, Picker::Select(open))) = picker::open_mut(s) else {
        return;
    };
    let id = open.items[index].0;
    picker::answer(s, Answer::Select(Some(id)), tx);
}

fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some((_, Picker::Select(open))) = picker::open_mut(s) else {
        return false;
    };
    match &event.key {
        Key::Down => open.step(1),
        Key::Up if event.mods.alt => {
            picker::cancel(s, tx);
            return true;
        }
        Key::Up => open.step(-1),
        Key::PageDown => open.step(PAGE),
        Key::PageUp => open.step(-PAGE),
        Key::Home => open.end(false),
        Key::End => open.end(true),
        Key::Text(text) if text == " " && open.typing() => open.type_text(text, Instant::now()),
        Key::Enter | Key::Tab => {
            match open.at {
                Some(at) => choose(s, at, tx),
                None => picker::cancel(s, tx),
            }
            return true;
        }
        Key::Text(text) if text == " " => {
            if let Some(at) = open.at {
                choose(s, at, tx);
            }
            return true;
        }
        Key::Text(text) if !event.mods.ctrl && !event.mods.alt => {
            open.type_text(text, Instant::now());
        }
        _ => return false,
    }
    if let Some(at) = open.at {
        tx.scroll_into_view_in(KEY, key_of(at));
    }
    true
}

pub(super) fn scene(s: &mut State, many: bool) {
    let item = |id: u32, label: &str, group: &str| SelectItem {
        id,
        label: label.into(),
        group: group.into(),
        selected: id == 3,
        disabled: id == 5,
    };
    let items = if many {
        (0..240)
            .map(|id| item(id, &format!("Country number {id}"), ""))
            .collect()
    } else {
        vec![
            item(1, "No preference", ""),
            item(2, "Window", "Economy"),
            item(3, "Aisle", "Economy"),
            item(4, "Extra leg room", "Economy"),
            item(5, "Lie-flat seat (sold out)", "Business"),
            item(6, "Private suite", "Business"),
        ]
    };
    super::scene_page(s, 12);
    s.handle_engine_event(solene_engine::EngineEvent::SelectRequested(SelectRequest {
        view_id: solene_core::ViewId::new(12),
        x: 200.0,
        y: 180.0,
        min_width: 220.0,
        items,
    }));
}
