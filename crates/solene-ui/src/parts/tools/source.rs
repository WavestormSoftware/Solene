//! The source of a page, in a tab next to it. The text lives here and not on
//! disk, so these tabs don't come back after a restart.

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use rune::{ClipboardContent, Color, El, ScrollSpec, Span, TextStyle, Tx, col, row, text};
use solene_core::TabId;
use solene_engine::{EngineCommand, EngineEvent};

use super::syntax::{Kind, Mode, cut, scan};
use super::{jobs, problem, shown_view};
use crate::icons;
use crate::shell::Shell;
use crate::state::{Notice, State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, sp};

pub(super) const PREFIX: &str = "solene://source";
const LINE: f32 = 20.0;
const SIZE: f32 = 12.5;
/// Of a letter in the monospaced font, for the width of long lines.
const LETTER: f32 = 7.6;
pub(super) const BAR: f32 = 44.0;
/// A longer line is drawn in pieces, else one minified file is one long shape.
const PIECE: usize = 600;
const MOST_MARKS: usize = 20_000;

#[derive(Clone, Copy)]
struct Row {
    start: u32,
    end: u32,
    /// From 1, or 0 when it goes on with the line before.
    line: u32,
    mode: Mode,
}

struct Code {
    text: String,
    rows: Vec<Row>,
    lines: u32,
    /// Letters in the longest row.
    widest: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Mark {
    row: u32,
    start: u32,
    end: u32,
}

enum Body {
    Loading,
    Ready(Arc<Code>),
    Failed,
}

struct Doc {
    of: String,
    body: Body,
    words: String,
    marks: Arc<Vec<Mark>>,
    at: usize,
    /// Goes up with every change of the marks.
    turn: u64,
}

#[derive(Default)]
pub(super) struct Sources {
    docs: HashMap<TabId, Doc>,
    /// Whether long lines run on past the edge.
    unwrapped: bool,
    /// Bring this row to the middle.
    show: Option<usize>,
}

fn index(text: String) -> Code {
    // Offsets are kept in 32 bits.
    let text = if text.len() > u32::MAX as usize {
        String::new()
    } else {
        text
    };
    let mut rows = Vec::with_capacity(text.len() / 40 + 1);
    let (mut mode, mut start, mut widest, mut lines) = (Mode::Text, 0, 0, 0);
    for line in text.split('\n') {
        lines += 1;
        let next = start + line.len() + 1;
        let shown = line.strip_suffix('\r').unwrap_or(line);
        let mut from = 0;
        loop {
            let mut to = (from + PIECE).min(shown.len());
            while !shown.is_char_boundary(to) {
                to += 1;
            }
            if to < shown.len() {
                to = cut(shown, to);
            }
            let piece = &shown[from..to];
            rows.push(Row {
                start: (start + from) as u32,
                end: (start + to) as u32,
                line: if from == 0 { lines } else { 0 },
                mode,
            });
            widest = widest.max(piece.chars().count() + piece.matches('\t').count() * 7);
            mode = scan(piece, mode, |_, _| {});
            from = to;
            if from >= shown.len() {
                break;
            }
        }
        start = next;
    }
    Code {
        text,
        rows,
        lines,
        widest,
    }
}

/// Where the words are. Capitals don't matter for a to z.
fn search(code: &Code, words: &str) -> Vec<Mark> {
    let needle = words.as_bytes();
    let hay = code.text.as_bytes();
    let mut marks = Vec::new();
    let Some(first) = needle.first() else {
        return marks;
    };
    let (low, high) = (first.to_ascii_lowercase(), first.to_ascii_uppercase());
    let (mut at, mut line) = (0, 0);
    while at + needle.len() <= hay.len() && marks.len() < MOST_MARKS {
        let here = hay[at] == low || hay[at] == high;
        if !here || !hay[at..at + needle.len()].eq_ignore_ascii_case(needle) {
            at += 1;
            continue;
        }
        while code
            .rows
            .get(line + 1)
            .is_some_and(|row| row.start as usize <= at)
        {
            line += 1;
        }
        marks.push(Mark {
            row: line as u32,
            start: at as u32,
            end: (at + needle.len()) as u32,
        });
        at += needle.len();
    }
    marks
}

fn doc(s: &State) -> Option<&Doc> {
    let tab = s.browser.active_tab()?;
    tab.url.starts_with(PREFIX).then_some(())?;
    s.parts.tools.sources.docs.get(&tab.id)
}

fn code(s: &State) -> Option<&Arc<Code>> {
    match &doc(s)?.body {
        Body::Ready(code) => Some(code),
        _ => None,
    }
}

pub(super) fn is_shown(s: &State) -> bool {
    code(s).is_some()
}

pub(super) fn open(s: &mut State, tx: &mut Tx) {
    let (Some(view_id), Some(tab)) = (shown_view(s), s.browser.active_tab()) else {
        return problem(s, "There is no page here");
    };
    let (from, url, private) = (tab.id, tab.url.clone(), tab.private);
    let of = s.browser.tabs.iter().position(|tab| tab.id == from);
    let id = s.browser.new_tab("", "Source");
    if let Some(tab) = s.browser.tab_mut(id) {
        tab.private = private;
    }
    if let Some(at) = of {
        s.browser.move_tab(id, at + 1);
    }
    let docs = &mut s.parts.tools.sources.docs;
    docs.retain(|tab, _| s.browser.tab(*tab).is_some());
    docs.insert(
        id,
        Doc {
            of: url.clone(),
            body: Body::Loading,
            words: String::new(),
            marks: Arc::default(),
            at: 0,
            turn: 0,
        },
    );
    s.select_tab(id);
    s.navigate_tab(id, format!("{PREFIX}?url={}", super::escape(&url)));
    let title = format!("Source of {}", host_of_url(&url));
    s.browser.set_title(id, title);
    tx.motion(s.motion().standard());
    s.query(
        |request_id| EngineCommand::GetPageSource {
            request_id,
            view_id,
        },
        move |s, event| {
            let EngineEvent::PageSource { source: html, .. } = event else {
                if let Some(doc) = s.parts.tools.sources.docs.get_mut(&id) {
                    doc.body = Body::Failed;
                }
                return;
            };
            jobs::run(
                s,
                move || Arc::new(index(html)),
                move |s, code, _| {
                    if let Some(doc) = s.parts.tools.sources.docs.get_mut(&id) {
                        doc.body = Body::Ready(code);
                    }
                },
            );
        },
    );
}

/// Look for these words in the tab in front. Gives the count later.
pub(super) fn find(s: &mut State, words: &str) {
    let Some(code) = code(s).cloned() else { return };
    let Some(id) = s.browser.active_tab_id() else {
        return;
    };
    let Some(doc) = s.parts.tools.sources.docs.get_mut(&id) else {
        return;
    };
    doc.turn += 1;
    doc.words = words.to_string();
    if words.trim().is_empty() {
        doc.marks = Arc::default();
        return super::find::answer(s, id, None);
    }
    let (turn, words) = (doc.turn, doc.words.clone());
    let work = move || Arc::new(search(&code, &words));
    jobs::run(s, work, move |s, marks, _| {
        let Some(doc) = s.parts.tools.sources.docs.get_mut(&id) else {
            return;
        };
        if doc.turn != turn {
            return;
        }
        doc.turn += 1;
        // Stay near where you were when a letter is added.
        let old = doc.marks.get(doc.at).map_or(0, |mark| mark.start);
        doc.at = marks.partition_point(|mark| mark.start < old);
        if doc.at == marks.len() {
            doc.at = 0;
        }
        doc.marks = marks;
        let (at, total) = (doc.at as u32, doc.marks.len() as u32);
        s.parts.tools.sources.show = doc_row(s, id);
        super::find::answer(s, id, Some((at, total)));
    });
}

fn doc_row(s: &State, id: TabId) -> Option<usize> {
    let doc = s.parts.tools.sources.docs.get(&id)?;
    doc.marks.get(doc.at).map(|mark| mark.row as usize)
}

pub(super) fn step(s: &mut State, forward: bool) {
    let Some(id) = s.browser.active_tab_id() else {
        return;
    };
    let Some(doc) = s.parts.tools.sources.docs.get_mut(&id) else {
        return;
    };
    let total = doc.marks.len();
    if total == 0 {
        return;
    }
    doc.at = (doc.at + if forward { 1 } else { total - 1 }) % total;
    doc.turn += 1;
    let answer = (doc.at as u32, total as u32);
    s.parts.tools.sources.show = doc_row(s, id);
    super::find::answer(s, id, Some(answer));
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    if let Some(row) = s.parts.tools.sources.show.take() {
        tx.scroll_center_in_instant("source-scroll", format!("source-{row}"));
    }
}

fn copy(s: &mut State, tx: &mut Tx) {
    let Some(code) = code(s) else { return };
    tx.copy_rich(ClipboardContent::new(code.text.clone()));
    s.notify(Notice::new("Copied the source").icon(&icons::COPY));
}

#[derive(Clone)]
struct Paint {
    style: TextStyle,
    text: Color,
    quiet: Color,
    kinds: [Color; 6],
    mark: Color,
    here: (Color, Color),
    wrap: bool,
    gutter: f32,
}

impl Paint {
    fn new(t: &ThemeTokens, wrap: bool, lines: u32) -> Self {
        let tint = |r, g, b| crate::theme::mix(Color::srgb_u8(r, g, b), t.text, 0.35);
        let (blue, green, amber) = if t.dark {
            (tint(110, 168, 254), tint(126, 203, 150), tint(240, 180, 90))
        } else {
            (tint(20, 80, 190), tint(20, 110, 60), tint(150, 80, 0))
        };
        Self {
            style: TextStyle::new(SIZE, 400.0)
                .lh(LINE)
                .family(ui::family(t, true)),
            text: t.text,
            quiet: t.text_muted,
            // In the order of `Kind`.
            kinds: [
                blue,
                t.text_secondary,
                green,
                t.text_muted,
                amber,
                t.text_secondary,
            ],
            mark: t.accent.alpha(0.28),
            here: (t.accent, t.accent_text),
            wrap,
            gutter: (lines.max(100).ilog10() + 1) as f32 * 8.0 + 28.0,
        }
    }
}

fn draw(code: &Code, i: usize, marks: &[Mark], at: usize, paint: &Paint) -> El {
    let row_data = code.rows[i];
    let (start, end) = (row_data.start as usize, row_data.end as usize);
    let piece = &code.text[start..end];
    let mut spans = Vec::new();
    scan(piece, row_data.mode, |range, kind: Kind| {
        spans.push(Span::new(range.start, range.end).color(paint.kinds[kind as usize]));
    });
    let first = marks.partition_point(|mark| (mark.end as usize) <= start);
    for (n, mark) in marks.iter().enumerate().skip(first) {
        if mark.start as usize >= end {
            break;
        }
        // A match can start in one piece and end in the next.
        let from = (mark.start as usize).max(start) - start;
        let to = (mark.end as usize).min(end) - start;
        let span = Span::new(from, to);
        spans.push(if n == at {
            span.bg(paint.here.0, 0.0).color(paint.here.1)
        } else {
            span.bg(paint.mark, 0.0)
        });
    }
    let number = if row_data.line > 0 {
        row_data.line.to_string()
    } else {
        String::new()
    };
    let number = text(number)
        .font(paint.style)
        .color(paint.quiet)
        .align(rune::Align::End)
        .w(paint.gutter - 20.0)
        .a11y_hidden();
    let words = text(piece.to_string())
        .font(paint.style)
        .color(paint.text)
        .spans(spans)
        .selectable(true);
    let words = if paint.wrap {
        words.wrap().grow(1.0).min_w(0.0)
    } else {
        words
    };
    row()
        .key(format!("source-{i}"))
        .w_full()
        .min_h(LINE)
        .gap(20.0)
        .pr(16.0)
        .child(number)
        .child(words)
}

pub(super) fn page(s: &State, t: &ThemeTokens) -> El {
    let Some(doc) = doc(s) else {
        return super::gone(s, t, "The source is no longer here");
    };
    let code = match &doc.body {
        Body::Ready(code) => code,
        Body::Failed => return super::gone(s, t, "The page didn't give its source"),
        Body::Loading => {
            return col().w_full().h_full().center().child(ui::words(
                t,
                "Reading the source",
                ui::size::BODY,
                ui::REGULAR,
                t.text_muted,
            ));
        }
    };
    let wrap = !s.parts.tools.sources.unwrapped;
    let paint = Paint::new(t, wrap, code.lines);
    let width = (code.widest as f32 * LETTER).max(200.0) + paint.gutter + 40.0;
    let mut version = DefaultHasher::new();
    (doc.turn, wrap, t.dark, &t.name).hash(&mut version);
    let (data, marks, at) = (Arc::clone(code), Arc::clone(&doc.marks), doc.at);
    let all = Arc::clone(code);
    let rows = col()
        .key("source-rows")
        .selection_group(true)
        .py(sp(t, 8.0))
        .virtual_rows(
            code.rows.len(),
            LINE,
            |_: &Shell, i| Cow::Owned(format!("source-{i}")),
            move |_: &Shell, i| draw(&data, i, &marks, at, &paint),
        )
        .virtual_rows_version(version.finish())
        .virtual_document_copy(1, move |range| {
            // The rows are cut from one text, so the selection is too.
            let at = |end: &rune::VirtualDocumentEndpoint| {
                let row = all.rows.get(end.row_index())?;
                Some(row.start as usize + end.byte_offset())
            };
            let (from, to) = (at(range.start())?, at(range.end())?);
            all.text.get(from..to).map(str::to_string)
        });
    let scroller = col().key("source-scroll").w_full().grow(1.0).min_h(0.0);
    let scroller = if wrap {
        scroller.scroll(ScrollSpec::default()).child(rows.w_full())
    } else {
        scroller.scroll_xy().child(rows.w(width))
    };
    let size = solene_services::filenames::size_text(code.text.len() as u64);
    let lines = if code.lines == 1 { "line" } else { "lines" };
    let bar = row()
        .w_full()
        .h(BAR)
        .px(sp(t, 16.0))
        .gap(sp(t, 4.0))
        .center_y()
        .child(
            ui::plain(
                t,
                doc.of.clone(),
                ui::size::SMALL,
                ui::REGULAR,
                t.text_secondary,
            )
            .truncate()
            .shrink()
            .min_w(0.0),
        )
        .child(ui::grow())
        .child(
            ui::number(
                t,
                format!("{} {lines}, {size}", code.lines),
                ui::size::SMALL,
                ui::REGULAR,
                t.text_muted,
            )
            .px(sp(t, 8.0)),
        )
        .child(
            IconButton::new("source-find", "Find", &icons::SEARCH)
                .action(s, "find.open")
                .small()
                .build(t, super::find::open),
        )
        .child(
            IconButton::new("source-wrap", "Wrap long lines", &icons::WRAP_TEXT)
                .active(wrap)
                .small()
                .build(t, |s, _| {
                    let sources = &mut s.parts.tools.sources;
                    sources.unwrapped = !sources.unwrapped;
                }),
        )
        .child(
            IconButton::new("source-copy", "Copy everything", &icons::COPY)
                .small()
                .build(t, copy),
        );
    col()
        .w_full()
        .h_full()
        .child(bar)
        .child(ui::rule(t))
        .child(scroller)
}

pub(super) fn scene(s: &mut State, words: &str) {
    super::scene_page(s, 11);
    let Some(tab) = s.browser.active_tab_id() else {
        return;
    };
    let text = include_str!("source_sample.html").to_string();
    let code = index(text);
    let marks = search(&code, words);
    let of = "https://en.wikipedia.org/wiki/Web_browser".to_string();
    s.navigate_tab(tab, format!("{PREFIX}?url={of}"));
    s.browser.set_title(tab, "Source of en.wikipedia.org");
    let total = marks.len() as u32;
    s.parts.tools.sources.docs.insert(
        tab,
        Doc {
            of,
            body: Body::Ready(Arc::new(code)),
            words: words.into(),
            marks: Arc::new(marks),
            at: 0,
            turn: 0,
        },
    );
    if !words.is_empty() {
        super::find::show(s, words, Some((0, total)));
    }
}

#[cfg(test)]
mod tests;
