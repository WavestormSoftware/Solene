//! Reader view: only the article, drawn by Rune itself. The page stays alive
//! behind it, so going back is instant.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use rune::{ImageLimits, Pixels, Tx, raster_rgba_contain};
use solene_core::{TabId, ViewId, settings::Value};
use solene_engine::{EngineCommand, EngineEvent};
use solene_services::readability::{Article, Direction, EXTRACT_SCRIPT, PROBABLY_READABLE_SCRIPT};

use super::article::{self, Block, Kind};
use super::{jobs, problem, shown_view};
use crate::state::{State, is_http_or_https};

mod view;
pub(super) use view::page;

pub(super) const PREFIX: &str = "solene://reader";
const MOST_PICTURES: usize = 80;
const AT_ONCE: usize = 4;
const PICTURE_BYTES: u32 = 12 * 1024 * 1024;

#[derive(Clone)]
enum Picture {
    Loading,
    Ready(Pixels, f32, f32),
    Failed,
}

#[derive(Default)]
struct Text {
    title: String,
    byline: String,
    site: String,
    published: String,
    minutes: u32,
    rtl: bool,
    blocks: Arc<Vec<Block>>,
}

struct Reading {
    /// The address of the reader page itself.
    at: String,
    article: Arc<Text>,
    pictures: Arc<HashMap<String, Picture>>,
    waiting: VecDeque<String>,
    loading: usize,
    /// Goes up when a picture comes in.
    turn: u32,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub(super) enum Paper {
    #[default]
    Auto,
    Light,
    Sepia,
    Dark,
}

#[derive(Default)]
pub(super) struct Reader {
    /// Pages that look like an article.
    readable: HashSet<ViewId>,
    /// Loaded, but not looked at yet.
    unseen: HashSet<ViewId>,
    open: HashMap<TabId, Reading>,
    paper: Paper,
    asking: bool,
}

fn reading(s: &State) -> Option<&Reading> {
    let tab = s.browser.active_tab()?;
    let reading = s.parts.tools.reader.open.get(&tab.id)?;
    (reading.at == tab.url).then_some(reading)
}

pub(super) fn is_open(s: &State) -> bool {
    s.browser
        .active_tab()
        .is_some_and(|tab| tab.url.starts_with(PREFIX))
}

/// Whether Reader view has something to show for the page in front.
pub(super) fn available(s: &State) -> bool {
    is_open(s) || shown_view(s).is_some_and(|view| s.parts.tools.reader.readable.contains(&view))
}

pub(super) fn event(s: &mut State, event: &EngineEvent) -> bool {
    let reader = &mut s.parts.tools.reader;
    match event {
        EngineEvent::LoadStarted { view_id, .. }
        | EngineEvent::Crashed { view_id, .. }
        | EngineEvent::ViewClosed { view_id } => {
            reader.unseen.remove(view_id);
            reader.readable.remove(view_id)
        }
        EngineEvent::LoadFinished { view_id, .. } => {
            reader.unseen.insert(*view_id);
            false
        }
        _ => false,
    }
}

/// Look whether the page in front is an article, once for every load. Pages in
/// the background wait until you see them.
pub(super) fn poll(s: &mut State) {
    let Some(view_id) = shown_view(s) else { return };
    if !s.parts.tools.reader.unseen.remove(&view_id) {
        return;
    }
    let tab = s.browser.active_tab();
    if !tab.is_some_and(|tab| is_http_or_https(&tab.url)) {
        return;
    }
    s.query(
        |request_id| EngineCommand::RunScript {
            request_id,
            view_id,
            source: PROBABLY_READABLE_SCRIPT.into(),
        },
        move |s, event| {
            if let EngineEvent::ScriptResult { json, .. } = event
                && json.as_deref() == Some("true")
            {
                s.parts.tools.reader.readable.insert(view_id);
            }
        },
    );
}

pub(super) fn toggle(s: &mut State, tx: &mut Tx) {
    if is_open(s) {
        return close(s, tx);
    }
    let (Some(view_id), Some(tab)) = (shown_view(s), s.browser.active_tab()) else {
        return problem(s, "There is no page to read");
    };
    let (id, url) = (tab.id, tab.url.clone());
    if !is_http_or_https(&url) {
        return problem(s, "Reader view works on web pages");
    }
    if std::mem::replace(&mut s.parts.tools.reader.asking, true) {
        return;
    }
    s.query(
        |request_id| EngineCommand::RunScript {
            request_id,
            view_id,
            source: EXTRACT_SCRIPT.into(),
        },
        move |s, event| {
            let json = match event {
                EngineEvent::ScriptResult { json, .. } => json.unwrap_or_default(),
                _ => String::new(),
            };
            jobs::run(
                s,
                move || extract(&json),
                move |s, article, tx| {
                    s.parts.tools.reader.asking = false;
                    // You went somewhere else in the meantime.
                    if s.browser.tab(id).is_none_or(|tab| tab.url != url) {
                        return;
                    }
                    match article {
                        Some(article) => show(s, id, &url, article, tx),
                        None => problem(s, "There is no article on this page"),
                    }
                },
            );
        },
    );
}

fn extract(json: &str) -> Option<Text> {
    // The script gives a string, which the engine wraps as JSON once more.
    let inner = serde_json::from_str::<String>(json).ok();
    let article = Article::from_json(inner.as_deref().unwrap_or(json))?;
    let mut blocks = article::read(&article.content);
    // The title stands above the text already.
    if blocks.first().is_some_and(|first| {
        matches!(first.kind, Kind::Heading(_)) && first.words.text == article.title
    }) {
        blocks.remove(0);
    }
    if blocks.is_empty() {
        return None;
    }
    Some(Text {
        minutes: article.reading_minutes(),
        rtl: article.direction == Direction::RightToLeft,
        published: day(&article.published),
        title: article.title,
        byline: article.byline,
        site: article.site_name,
        blocks: Arc::new(blocks),
    })
}

/// `29 December 2026`, or nothing when the page wrote something else.
fn day(published: &str) -> String {
    let date = published.get(..10).unwrap_or("");
    let date = super::calendar::parse(solene_engine::DateInputKind::Date, date).date;
    date.map_or_else(String::new, |date| {
        let month = super::calendar::MONTHS[date.month as usize - 1];
        format!("{} {month} {}", date.day, date.year)
    })
}

fn show(s: &mut State, id: TabId, url: &str, article: Text, tx: &mut Tx) {
    let at = format!("{PREFIX}?url={}", super::escape(url));
    let title = article.title.clone();
    let mut waiting: VecDeque<String> = VecDeque::new();
    for block in article.blocks.iter() {
        if let Kind::Image { src, .. } = &block.kind {
            // A secure page doesn't load anything over an open line.
            let safe = src.starts_with("https://") || url.starts_with("http://");
            if safe && !waiting.contains(src) && waiting.len() < MOST_PICTURES {
                waiting.push_back(src.clone());
            }
        }
    }
    let pictures = waiting.iter().map(|src| (src.clone(), Picture::Loading));
    let reading = Reading {
        at: at.clone(),
        article: Arc::new(article),
        pictures: Arc::new(pictures.collect()),
        waiting,
        loading: 0,
        turn: 0,
    };
    let open = &mut s.parts.tools.reader.open;
    open.retain(|tab, _| s.browser.tab(*tab).is_some());
    open.insert(id, reading);
    s.navigate_tab(id, at);
    if !title.is_empty() {
        s.browser.set_title(id, title);
    }
    load(s, id);
    tx.motion(s.motion().standard());
    if s.browser.active_tab_id() == Some(id) {
        tx.focus_when_shown("reader-text", false);
    }
}

/// Get the next pictures, a few at a time.
fn load(s: &mut State, id: TabId) {
    while let Some(reading) = s.parts.tools.reader.open.get_mut(&id) {
        if reading.loading >= AT_ONCE {
            return;
        }
        let Some(src) = reading.waiting.pop_front() else {
            return;
        };
        reading.loading += 1;
        let (at, url) = (reading.at.clone(), src.clone());
        s.query(
            |request_id| EngineCommand::Fetch {
                request_id,
                url,
                max_bytes: PICTURE_BYTES,
            },
            move |s, event| {
                let bytes = match event {
                    EngineEvent::Fetched {
                        bytes,
                        status: 200..=299,
                        ..
                    } => bytes,
                    _ => Vec::new(),
                };
                jobs::run(
                    s,
                    move || decode(&bytes),
                    move |s, picture, _| {
                        let open = &mut s.parts.tools.reader.open;
                        let Some(reading) = open.get_mut(&id).filter(|now| now.at == at) else {
                            return;
                        };
                        reading.loading = reading.loading.saturating_sub(1);
                        reading.turn += 1;
                        Arc::make_mut(&mut reading.pictures).insert(src, picture);
                        load(s, id);
                    },
                );
            },
        );
    }
}

fn decode(bytes: &[u8]) -> Picture {
    // As wide as the widest column on a sharp screen.
    match raster_rgba_contain(bytes, 1920, 4096, ImageLimits::default()) {
        // What counts pixels rather than shows something.
        Ok((width, height, _)) if width < 8 || height < 8 => Picture::Failed,
        Ok((width, height, rgba)) => Picture::Ready(
            Pixels::from_rgba(width, height, rgba),
            width as f32,
            height as f32,
        ),
        Err(_) => Picture::Failed,
    }
}

pub(super) fn close(s: &mut State, tx: &mut Tx) {
    let Some(tab) = s.browser.active_tab() else {
        return;
    };
    let (id, page) = (tab.id, super::origin(&tab.url));
    let known = s.parts.tools.reader.open.remove(&id).is_some();
    tx.motion(s.motion().standard());
    if known && tab_can_go_back(s, id) {
        s.go_back();
    } else if let Some(page) = page {
        s.navigate_tab(id, page);
    }
    tx.focus_when_shown("page-surface", false);
}

fn tab_can_go_back(s: &State, id: TabId) -> bool {
    s.browser
        .tab(id)
        .is_some_and(|tab| tab.navigation.can_go_back)
}

/// Follow a link: here, or in a new tab with Ctrl.
fn follow(s: &mut State, url: &str, tx: &mut Tx) {
    if !is_http_or_https(url) {
        return;
    }
    if tx.mods().ctrl {
        s.open_url_in_new_tab(url);
    } else {
        s.navigate_active(url);
        tx.focus_when_shown("page-surface", false);
    }
}

fn set(s: &mut State, key: &str, value: Value) {
    let mut next = s.config.clone();
    next.set(key, value);
    s.commit_config(next);
}

/// What zooming means while you read. Nothing means back to the usual size.
pub(super) fn resize(s: &mut State, by: Option<i64>) {
    let size = by.map_or(19, |by| {
        (s.config.int("pages.reader_size") + by).clamp(14, 30)
    });
    set(s, "pages.reader_size", Value::Int(size));
}

pub(super) fn scene(s: &mut State) {
    super::scene_page(s, 11);
    let Some(id) = s.browser.active_tab_id() else {
        return;
    };
    let content = include_str!("reader_sample.html");
    let url = "https://en.wikipedia.org/wiki/Web_browser";
    let at = format!("{PREFIX}?url={}", super::escape(url));
    let picture = |x: u32, y: u32| {
        let hill = 150.0 + 40.0 * (x as f32 / 90.0).sin();
        if (y as f32) < hill {
            [150 + (y / 3) as u8, 190, 225, 255]
        } else {
            [90, 140 - (y / 4) as u8, 95, 255]
        }
    };
    let rgba = (0..260u32).flat_map(|y| (0..640u32).flat_map(move |x| picture(x, y)));
    let picture = Picture::Ready(Pixels::from_rgba(640, 260, rgba.collect()), 640.0, 260.0);
    let reading = Reading {
        at: at.clone(),
        article: Arc::new(Text {
            title: "How a web browser turns text into a page".into(),
            byline: "R. Writer".into(),
            site: "Example".into(),
            published: "28 December 2026".into(),
            minutes: 4,
            rtl: false,
            blocks: Arc::new(article::read(content)),
        }),
        pictures: Arc::new(HashMap::from([(
            "https://example.com/hills.png".to_string(),
            picture,
        )])),
        waiting: VecDeque::new(),
        loading: 0,
        turn: 0,
    };
    s.navigate_tab(id, at);
    s.browser
        .set_title(id, "How a web browser turns text into a page");
    s.parts.tools.reader.open.insert(id, reading);
}

pub(super) fn scene_look(s: &mut State) {
    s.parts.tools.reader.paper = Paper::Sepia;
    s.popover = Some(view::LOOK.into());
}

#[cfg(test)]
mod tests;
