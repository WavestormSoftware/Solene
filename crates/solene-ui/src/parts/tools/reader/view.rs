use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use rune::{
    Align, Color, El, Family, Link, ScrollSpec, Side, Span, SurfaceFit, TextStyle, col, el, row,
    text,
};

use super::super::article::{self, Block, Inline, Kind};
use super::{Paper, Picture, Text, close, follow, set};
use crate::icons;
use crate::shell::{Shell, on};
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Slide, sp};
use solene_core::settings::Value;

const BAR: f32 = 44.0;
pub(super) const LOOK: &str = "reader-look";
const STEP: f32 = 28.0;

#[derive(Clone)]
struct Look {
    paper: Color,
    ink: Color,
    quiet: Color,
    line: Color,
    shade: Color,
    link: Color,
    mark: Color,
    face: Family,
    mono: Family,
    size: f32,
    width: f32,
    rtl: bool,
    corner: f32,
}

/// Good book faces, the first that is on this computer wins.
const SERIF: Family = Family::Named(
    "Source Serif 4, Literata, Charter, Noto Serif, Georgia, Liberation Serif, DejaVu Serif, serif",
);

impl Look {
    fn new(s: &State, t: &ThemeTokens, rtl: bool) -> Self {
        let rgb = |hex: u32| {
            let [_, r, g, b] = hex.to_be_bytes();
            Color::srgb_u8(r, g, b)
        };
        let (paper, ink, link) = match s.parts.tools.reader.paper {
            Paper::Auto => (t.page_bg, t.text, t.accent),
            Paper::Light => (rgb(0xffffff), rgb(0x1d1d1f), rgb(0x1f5fbf)),
            Paper::Sepia => (rgb(0xf5ecd9), rgb(0x43352a), rgb(0x8a4b12)),
            Paper::Dark => (rgb(0x1b1b1d), rgb(0xd9d9dc), rgb(0x8fbcff)),
        };
        let serif = s.config.text("pages.reader_font") != "sans";
        Self {
            paper,
            ink,
            // Colours mix in linear light, where dark ink fades much sooner.
            quiet: crate::theme::mix(ink, paper, if ink.r < paper.r { 0.14 } else { 0.4 }),
            line: ink.alpha(0.14),
            shade: ink.alpha(0.06),
            link,
            mark: Color::srgb_u8(255, 200, 60).alpha(0.4),
            face: if serif { SERIF } else { Family::Sans },
            mono: ui::family(t, true),
            size: s.config.int("pages.reader_size") as f32,
            width: s.config.int("pages.reader_width") as f32,
            rtl,
            corner: ui::radius(t, 8.0),
        }
    }

    fn style(&self, size: f32, weight: f32) -> TextStyle {
        TextStyle::new(size, weight)
            .family(self.face)
            .lh((size * 1.6).round())
    }

    /// Any text of the article.
    fn words(&self, words: &Inline, style: TextStyle, color: Color) -> El {
        let mut spans = Vec::new();
        for (Range { start, end }, look) in &words.styles {
            let has = |style| look & style != 0;
            let mut span = Span::new(*start, *end);
            if has(article::BOLD) {
                span = span.bold();
            }
            if has(article::ITALIC) {
                span = span.italic();
            }
            if has(article::MONO) {
                span = span.mono().size(style.size * 0.88).bg(self.shade, 2.0);
            }
            if has(article::SMALL) {
                span = span.size(style.size * 0.75);
            }
            if has(article::MARK) {
                span = span.bg(self.mark, 1.0);
            }
            if has(article::UNDER) {
                span = span.underline(self.quiet);
            }
            spans.push(span);
        }
        for (range, _) in &words.links {
            let span = Span::new(range.start, range.end);
            spans.push(span.color(self.link).underline(self.link.alpha(0.4)));
        }
        let mut element = text(words.text.clone())
            .font(style)
            .color(color)
            .spans(spans)
            .wrap()
            .selectable(true)
            .align(if self.rtl { Align::End } else { Align::Start });
        for (range, url) in &words.links {
            element = element.link(Link::new(range.clone(), url.clone()).href(url.clone()));
        }
        if !words.links.is_empty() {
            // Rune's own menu would open links in another browser.
            element = element
                .link_menu(false)
                .on_link(move |shell: &mut Shell, url: &str, tx| {
                    let url = url.to_string();
                    on(move |s, tx| follow(s, &url, tx))(shell, tx);
                });
        }
        element
    }
}

fn head(look: &Look, article: &Text) -> El {
    let plain = |text: &str| Inline {
        text: text.to_string(),
        ..Inline::default()
    };
    let title = look.style(look.size * 1.8, 700.0);
    let title = title.lh((look.size * 1.8 * 1.2).round()).tracking(-0.3);
    let small = look.style((look.size * 0.8).max(13.0), 400.0);
    let mut head = col().w_full().gap(12.0).pt(40.0).pb(look.size * 1.4).child(
        look.words(&plain(&article.title), title, look.ink)
            .w_full()
            .role("heading"),
    );
    let unit = if article.minutes == 1 {
        "minute"
    } else {
        "minutes"
    };
    let time = format!("{} {unit} to read", article.minutes);
    let facts = [&article.byline, &article.site, &article.published, &time];
    let facts: Vec<&str> = facts
        .into_iter()
        .filter(|fact| !fact.is_empty())
        .map(String::as_str)
        .collect();
    head = head.child(
        look.words(&plain(&facts.join("  ·  ")), small, look.quiet)
            .w_full(),
    );
    head.child(el().w_full().h(1.0).fill(look.line))
}

fn draw(
    look: &Look,
    block: &Block,
    next: Option<&Block>,
    pictures: &super::HashMap<String, Picture>,
) -> El {
    let inner = look.width - STEP * f32::from(block.indent);
    let body = match &block.kind {
        Kind::Paragraph => look
            .words(&block.words, look.style(look.size, 400.0), look.ink)
            .w_full(),
        Kind::Heading(level) => {
            let scale = [1.45, 1.45, 1.25, 1.1][usize::from(*level).min(4) - 1];
            let size = look.size * scale;
            let style = look.style(size, 700.0).lh((size * 1.3).round());
            look.words(&block.words, style, look.ink)
                .w_full()
                .role("heading")
        }
        Kind::Caption => {
            let style = look.style((look.size * 0.82).max(12.0), 400.0);
            look.words(&block.words, style, look.quiet).w_full()
        }
        Kind::Code => {
            let size = (look.size * 0.82).max(12.0);
            let style = TextStyle::new(size, 400.0)
                .family(look.mono)
                .lh((size * 1.5).round());
            let code = text(block.words.text.clone())
                .font(style)
                .color(look.ink)
                .selectable(true);
            row()
                .w_full()
                .fill(look.shade)
                .radius(look.corner)
                .child(row().w_full().scroll_x().child(code.px(16.0).py(12.0)))
        }
        Kind::Rule => el().w_full().h(1.0).fill(look.line),
        Kind::Image { src, alt } => picture(look, pictures.get(src), alt, inner),
        Kind::Table(rows, head) => table(look, rows, *head),
    };
    // Headings stand closer to what they name than to what came before.
    let (above, below) = match &block.kind {
        Kind::Heading(_) => (look.size * 0.9, look.size * 0.35),
        Kind::Caption => (0.0, look.size * 1.1),
        Kind::Image { .. } => (look.size * 0.4, look.size * 0.5),
        Kind::Rule => (look.size * 0.8, look.size * 1.6),
        _ if block.indent > 0 && next.is_some_and(|next| next.indent > 0) => {
            (0.0, look.size * 0.45)
        }
        _ => (0.0, look.size * 1.0),
    };
    let mut line = row().w_full();
    if block.indent > 0 {
        let marked = block.marker.is_some();
        let before = STEP * f32::from(block.indent - u8::from(marked));
        line = line.pl(before);
        if let Some(marker) = &block.marker {
            line = line.child(
                text(marker.clone())
                    .font(look.style(look.size, 400.0))
                    .color(look.quiet)
                    .nowrap()
                    .w(STEP),
            );
        }
    }
    if block.quote {
        line = line
            .gap(18.0)
            .child(el().w(3.0).h_full().radius(1.5).fill(look.line));
    }
    line.child(body.shrink().min_w(0.0).grow(1.0))
        .pt(above.round())
        .pb(below.round())
}

fn picture(look: &Look, picture: Option<&Picture>, alt: &str, room: f32) -> El {
    match picture {
        Some(Picture::Ready(pixels, width, height)) => {
            // Never larger than it is, nor taller than one can take in.
            let scale = (room / width).min(720.0 / height).min(1.0);
            let shown = el()
                .role("image")
                .label(alt.to_string())
                .size(width * scale, height * scale)
                .radius(look.corner)
                .pixels_fit(pixels, SurfaceFit::Fit);
            row().w_full().justify_center().child(shown)
        }
        Some(Picture::Loading) => el()
            .w_full()
            .h(200.0)
            .radius(look.corner)
            .fill(look.shade)
            .a11y_hidden(),
        Some(Picture::Failed) | None => {
            if alt.is_empty() {
                return el();
            }
            let note = Inline {
                text: alt.to_string(),
                ..Inline::default()
            };
            let style = look.style((look.size * 0.82).max(12.0), 400.0);
            row()
                .w_full()
                .gap(10.0)
                .px(14.0)
                .py(10.0)
                .radius(look.corner)
                .fill(look.shade)
                .center_y()
                .child(ui::glyph(&icons::IMAGE, 16.0, look.quiet))
                .child(look.words(&note, style, look.quiet).shrink().min_w(0.0))
        }
    }
}

fn table(look: &Look, rows: &[Vec<Inline>], head: bool) -> El {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).min(24);
    let size = (look.size * 0.84).max(12.0);
    let widths: Vec<f32> = (0..columns)
        .map(|n| {
            let cells = rows.iter().filter_map(|row| row.get(n));
            let lines = cells.flat_map(|cell| cell.text.lines());
            let longest = lines.map(|line| line.chars().count()).max().unwrap_or(0);
            (longest as f32 * size * 0.66 + 26.0).clamp(64.0, 300.0)
        })
        .collect();
    let mut all = col();
    for (n, cells) in rows.iter().take(500).enumerate() {
        let first = head && n == 0;
        let mut line = row();
        for (cell, width) in cells.iter().zip(&widths) {
            let style = look.style(size, if first { 700.0 } else { 400.0 });
            let cell = look.words(cell, style, look.ink).w_full();
            line = line.child(col().w(*width).px(12.0).py(8.0).child(cell));
        }
        if first {
            line = line.fill(look.shade);
        }
        all = all.child(line).child(el().w_full().h(1.0).fill(look.line));
    }
    row().w_full().child(row().w_full().scroll_x().child(all))
}

/// The text of a part of the article, also of what is scrolled away.
fn copied(blocks: &[Block], title: &str, range: &rune::VirtualDocumentCopyRange) -> Option<String> {
    let (start, end) = (range.start(), range.end());
    let text = |row: usize| match row.checked_sub(1) {
        None => Some(title),
        Some(at) => blocks.get(at).map(|block| block.words.text.as_str()),
    };
    if start.row_index() == end.row_index() {
        return None;
    }
    let first = text(start.row_index())?;
    let mut out = first
        .get(start.byte_offset()..)
        .unwrap_or(first)
        .to_string();
    for row in start.row_index() + 1..end.row_index() {
        out.push_str("\n\n");
        out.push_str(text(row)?);
    }
    let last = text(end.row_index())?;
    out.push_str("\n\n");
    out.push_str(last.get(..end.byte_offset()).unwrap_or(last));
    Some(out)
}

pub(in crate::parts::tools) fn page(s: &State, t: &ThemeTokens) -> El {
    let Some(reading) = super::reading(s) else {
        return super::super::gone(s, t, "The article is no longer here");
    };
    let look = Arc::new(Look::new(s, t, reading.article.rtl));
    let blocks = Arc::clone(&reading.article.blocks);
    let pictures = Arc::clone(&reading.pictures);
    let mut version = DefaultHasher::new();
    (reading.turn, s.parts.tools.reader.paper, t.dark, &t.name).hash(&mut version);
    [look.size, look.width].map(f32::to_bits).hash(&mut version);
    s.config.text("pages.reader_font").hash(&mut version);
    let copy = (Arc::clone(&blocks), reading.article.title.clone());
    let (drawn, article) = (Arc::clone(&look), Arc::clone(&reading.article));
    let count = blocks.len() + 2;
    let text = col()
        .w_full()
        .selection_group(true)
        .virtual_rows(
            count,
            look.size * 5.0,
            |_: &Shell, i| Cow::Owned(format!("reader-{i}")),
            move |_: &Shell, i| {
                let content = match i.checked_sub(1) {
                    None => Some(head(&drawn, &article)),
                    Some(at) => blocks
                        .get(at)
                        .map(|block| draw(&drawn, block, blocks.get(at + 1), &pictures)),
                };
                let content = content.unwrap_or_else(|| el().h(96.0));
                row()
                    .key(format!("reader-{i}"))
                    .w_full()
                    .px(24.0)
                    .justify_center()
                    .child(col().w_full().max_w(drawn.width).child(content))
            },
        )
        .virtual_rows_version(version.finish())
        .virtual_document_copy(1, move |range| copied(&copy.0, &copy.1, range));
    let scroller = col()
        .key("reader-text")
        .role("article")
        .label(reading.article.title.clone())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(look.paper)
        .focusable(true)
        .no_focus_ring()
        .scroll(ScrollSpec::default())
        .child(text);
    col()
        .w_full()
        .h_full()
        .child(bar(s, t))
        .child(ui::rule(t))
        .child(scroller)
}

fn bar(s: &State, t: &ThemeTokens) -> El {
    let from = s
        .browser
        .active_tab()
        .and_then(|tab| super::super::origin(&tab.url))
        .map(|url| host_of_url(&url))
        .unwrap_or_default();
    let open = s.popover.as_deref() == Some(LOOK);
    let mut look = IconButton::new(LOOK, "Text and colours", &icons::LETTERS)
        .active(open)
        .small()
        .build(t, |s, tx| s.toggle_popover(LOOK, tx));
    if open {
        look = look.portal(
            ui::ROOT,
            ui::popover(t, "reader-look-panel", options(s, t))
                .anchored_fit(LOOK, Side::Bottom, Align::End, 6.0)
                .modal_tx(true, on(|s: &mut State, tx| s.close_popover(tx))),
        );
    }
    row()
        .w_full()
        .h(BAR)
        .px(sp(t, 16.0))
        .gap(sp(t, 8.0))
        .center_y()
        .child(ui::glyph(&icons::BOOK_OPEN, 15.0, t.text_muted))
        .child(
            ui::plain(t, from, ui::size::SMALL, ui::REGULAR, t.text_secondary)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(ui::grow())
        .child(look)
        .child(
            IconButton::new("reader-close", "Close reader view", &icons::X)
                .action(s, "page.reader")
                .small()
                .build(t, close),
        )
}

fn options(s: &State, t: &ThemeTokens) -> El {
    let paper = match s.parts.tools.reader.paper {
        Paper::Auto => "auto",
        Paper::Light => "light",
        Paper::Sepia => "sepia",
        Paper::Dark => "dark",
    };
    let slide = |key: &'static str, name: &str, id: &str, min, max, step| {
        let slide = Slide {
            value: s.config.int(key),
            min,
            max,
            step,
            unit: "",
        };
        ui::slider(
            t,
            id.to_string(),
            name.to_string(),
            slide,
            move |s, value, _| {
                set(s, key, Value::Int(value));
            },
        )
    };
    let line = |name: &str, control: El| {
        row()
            .w_full()
            .h(40.0)
            .gap(sp(t, 16.0))
            .center_y()
            .child(ui::words(t, name, ui::size::BODY, ui::MEDIUM, t.text))
            .child(ui::grow())
            .child(control)
    };
    col()
        .role("dialog")
        .label("Text and colours")
        .w(sp(t, 340.0))
        .px(sp(t, 16.0))
        .py(sp(t, 10.0))
        .child(line(
            "Paper",
            ui::segmented(
                t,
                "reader-paper",
                "Paper",
                &[
                    ("auto", "Auto"),
                    ("light", "Light"),
                    ("sepia", "Sepia"),
                    ("dark", "Dark"),
                ],
                paper,
                |s, paper, _| {
                    s.parts.tools.reader.paper = match paper {
                        "light" => Paper::Light,
                        "sepia" => Paper::Sepia,
                        "dark" => Paper::Dark,
                        _ => Paper::Auto,
                    };
                },
            ),
        ))
        .child(line(
            "Font",
            ui::segmented(
                t,
                "reader-font",
                "Font",
                &[("serif", "Serif"), ("sans", "Sans")],
                if s.config.text("pages.reader_font") == "sans" {
                    "sans"
                } else {
                    "serif"
                },
                |s, font, _| set(s, "pages.reader_font", Value::text(font)),
            ),
        ))
        .child(line(
            "Size",
            slide("pages.reader_size", "Text size", "reader-size", 14, 30, 1),
        ))
        .child(line(
            "Width",
            slide("pages.reader_width", "Width", "reader-width", 480, 960, 20),
        ))
}
