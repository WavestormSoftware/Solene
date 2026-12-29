//! The clean HTML of an article, as blocks that Rune can draw. What comes in
//! went through `solene_services::readability`, so it is simple and well
//! formed; anything unknown is read as text.

use std::ops::Range;

pub(super) const BOLD: u8 = 1;
pub(super) const ITALIC: u8 = 2;
pub(super) const MONO: u8 = 4;
pub(super) const MARK: u8 = 8;
pub(super) const SMALL: u8 = 16;
pub(super) const UNDER: u8 = 32;
const STYLES: [(u8, &[&str]); 6] = [
    (BOLD, &["b", "strong", "dt", "th"]),
    (ITALIC, &["i", "em", "cite", "dfn", "var"]),
    (MONO, &["code", "kbd", "samp"]),
    (MARK, &["mark"]),
    (SMALL, &["sub", "sup", "rt", "small"]),
    (UNDER, &["ins"]),
];

/// Text with its styles and links by byte range.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Inline {
    pub(super) text: String,
    pub(super) styles: Vec<(Range<usize>, u8)>,
    pub(super) links: Vec<(Range<usize>, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    Paragraph,
    Heading(u8),
    Caption,
    Code,
    Rule,
    Image {
        src: String,
        alt: String,
    },
    /// Rows of cells, and whether the first row names the columns.
    Table(Vec<Vec<Inline>>, bool),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Block {
    pub(super) kind: Kind,
    pub(super) words: Inline,
    /// `1.` or a bullet, on the first block of an item.
    pub(super) marker: Option<String>,
    /// How many lists it is in.
    pub(super) indent: u8,
    pub(super) quote: bool,
}

#[derive(Default)]
struct Table {
    rows: Vec<Vec<Inline>>,
    head: bool,
}

#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    now: Inline,
    /// Open elements that style text, with how often each is open.
    open: [u16; 6],
    link: Option<(usize, String)>,
    heading: Option<u8>,
    caption: bool,
    pre: bool,
    quote: u16,
    /// Number of the next item, or nothing for bullets.
    lists: Vec<Option<u32>>,
    described: u8,
    marker: Option<String>,
    table: Option<Table>,
}

pub(super) fn read(html: &str) -> Vec<Block> {
    let mut reader = Reader::default();
    let mut rest = html;
    while !rest.is_empty() {
        let text = rest.find('<').unwrap_or(rest.len());
        reader.text(&decode(&rest[..text]));
        rest = &rest[text..];
        if rest.is_empty() {
            break;
        }
        let end = tag_end(rest);
        reader.tag(&rest[1..end]);
        rest = rest.get(end + 1..).unwrap_or("");
    }
    reader.finish();
    reader.blocks
}

/// The `>` of a tag. One inside quotes doesn't count.
fn tag_end(text: &str) -> usize {
    let mut quote = 0;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'"' | b'\'' if quote == 0 => quote = byte,
            _ if quote == byte => quote = 0,
            b'>' if quote == 0 => return at,
            _ => {}
        }
    }
    text.len()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    loop {
        let at = rest.find(name)?;
        let after = rest[at + name.len()..].trim_start();
        let before = rest[..at].ends_with(char::is_whitespace);
        if let (true, Some(value)) = (before, after.strip_prefix('=')) {
            let value = value.trim_start();
            let quote = value.chars().next().filter(|ch| matches!(ch, '"' | '\''));
            let value = match quote {
                Some(quote) => value[1..].split(quote).next().unwrap_or(""),
                None => value.split(char::is_whitespace).next().unwrap_or(""),
            };
            return Some(decode(value));
        }
        rest = &rest[at + name.len()..];
    }
}

pub(super) fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // No name that is known here is longer.
        let end = rest.bytes().take(12).position(|byte| byte == b';');
        let found = end.and_then(|end| {
            let name = &rest[1..end];
            let letter = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let code = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((letter, end + 1))
        });
        match found {
            Some((letter, used)) => {
                out.push(letter);
                rest = &rest[used..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

impl Reader {
    fn style(&self) -> u8 {
        STYLES
            .iter()
            .zip(self.open)
            .filter(|(_, open)| *open > 0)
            .fold(0, |all, ((style, _), _)| all | style)
    }

    fn text(&mut self, text: &str) {
        let start = self.now.text.len();
        if self.pre {
            self.now.text.push_str(text);
        } else {
            for ch in text.chars() {
                // Spaces fold into one, except the ones that must stay.
                if ch.is_whitespace() && ch != '\u{a0}' {
                    let last = self.now.text.chars().next_back();
                    if last.is_some_and(|last| last != ' ' && last != '\n') {
                        self.now.text.push(' ');
                    }
                } else {
                    self.now.text.push(ch);
                }
            }
        }
        let (end, style) = (self.now.text.len(), self.style());
        if style != 0 && end > start {
            self.now.styles.push((start..end, style));
        }
    }

    /// Start over, also for a link that is still open.
    fn clear(&mut self) {
        self.now = Inline::default();
        if let Some((start, _)) = &mut self.link {
            *start = 0;
        }
    }

    fn end_link(&mut self) {
        if let Some((start, url)) = self.link.take() {
            let range = start.min(self.now.text.len())..self.now.text.len();
            if !self.now.text[range.clone()].trim().is_empty() {
                self.now.links.push((range, url));
            }
        }
    }

    /// The words so far, without the space around them.
    fn take(&mut self) -> Option<Inline> {
        // A link around blocks goes on in the next one.
        let link = self.link.as_ref().map(|(_, url)| url.clone());
        self.end_link();
        let mut words = std::mem::take(&mut self.now);
        self.link = link.map(|url| (0, url));
        let end = words.text.trim_end().len();
        words.text.truncate(end);
        words.styles.retain_mut(|(range, _)| {
            range.end = range.end.min(end);
            range.start < range.end
        });
        words.links.retain_mut(|(range, _)| {
            range.end = range.end.min(end);
            range.start < range.end
        });
        (!words.text.trim().is_empty()).then_some(words)
    }

    fn push(&mut self, kind: Kind, words: Inline) {
        self.blocks.push(Block {
            kind,
            words,
            marker: self.marker.take(),
            indent: (self.lists.len() as u8 + self.described).min(6),
            quote: self.quote > 0,
        });
    }

    fn flush(&mut self) {
        if self.table.is_some() {
            // Paragraphs in a cell become lines.
            if !self.now.text.is_empty() && !self.now.text.ends_with('\n') {
                self.now.text.push('\n');
            }
            return;
        }
        let Some(words) = self.take() else { return };
        let kind = match (self.heading, self.pre, self.caption) {
            (Some(level), ..) => Kind::Heading(level),
            (_, true, _) => Kind::Code,
            (_, _, true) => Kind::Caption,
            _ => Kind::Paragraph,
        };
        self.push(kind, words);
    }

    fn cell(&mut self) {
        let words = self.take().unwrap_or_default();
        if let Some(row) = self.table.as_mut().and_then(|table| table.rows.last_mut()) {
            row.push(words);
        }
    }

    fn tag(&mut self, tag: &str) {
        let close = tag.starts_with('/');
        let name = tag
            .trim_start_matches('/')
            .split(|ch: char| ch.is_whitespace() || ch == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = name.as_str();
        // `dt` and `th` are blocks too, so they start before their style does.
        if !close {
            self.block(name, tag, true);
        }
        if let Some(at) = STYLES.iter().position(|(_, names)| names.contains(&name)) {
            self.open[at] = if close {
                self.open[at].saturating_sub(1)
            } else {
                self.open[at] + 1
            };
        }
        if close {
            self.block(name, tag, false);
        }
    }

    fn block(&mut self, name: &str, tag: &str, start: bool) {
        match name {
            "a" => {
                self.end_link();
                if start && let Some(url) = attribute(tag, "href") {
                    self.link = Some((self.now.text.len(), url));
                }
            }
            "br" if start => {
                let end = self.now.text.trim_end_matches(' ').len();
                if self.now.styles.iter().all(|(range, _)| range.end <= end) {
                    self.now.text.truncate(end);
                }
                self.now.text.push('\n');
            }
            "q" => self.now.text.push(if start { '“' } else { '”' }),
            "hr" if start => {
                self.flush();
                if self.table.is_none() {
                    self.push(Kind::Rule, Inline::default());
                }
            }
            "img" if start => self.image(tag),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush();
                self.heading = start.then(|| name.as_bytes()[1] - b'0');
            }
            "figcaption" | "caption" => {
                // The caption of a table comes before its rows.
                let table = (name == "caption").then(|| self.table.take()).flatten();
                self.flush();
                self.caption = start;
                self.table = table;
                if name == "caption" && !start {
                    let table = self.table.take();
                    self.caption = true;
                    self.flush();
                    self.caption = false;
                    self.table = table;
                }
            }
            "pre" => {
                self.flush();
                self.pre = start;
            }
            "blockquote" => {
                self.flush();
                self.quote = if start {
                    self.quote + 1
                } else {
                    self.quote.saturating_sub(1)
                };
            }
            "ul" | "ol" => {
                self.flush();
                if start {
                    let first = attribute(tag, "start").and_then(|n| n.parse().ok());
                    self.lists.push((name == "ol").then(|| first.unwrap_or(1)));
                } else {
                    self.lists.pop();
                    self.marker = None;
                }
            }
            "li" => {
                self.flush();
                if start && self.table.is_none() {
                    self.marker = Some(match self.lists.last_mut() {
                        Some(Some(next)) => {
                            let number = format!("{next}.");
                            *next = next.saturating_add(1);
                            number
                        }
                        _ => "•".into(),
                    });
                }
            }
            "dd" => {
                self.flush();
                self.described = u8::from(start);
            }
            "table" => {
                if start && self.table.is_none() {
                    self.flush();
                    self.table = Some(Table::default());
                } else if !start && let Some(table) = self.table.take() {
                    self.clear();
                    let filled = table.rows.iter().any(|row| !row.is_empty());
                    if filled {
                        self.push(Kind::Table(table.rows, table.head), Inline::default());
                    }
                }
            }
            "tr" if start => {
                if let Some(table) = &mut self.table {
                    table.rows.push(Vec::new());
                }
            }
            "th" | "td" => {
                if start {
                    self.clear();
                    if name == "th"
                        && let Some(table) = &mut self.table
                        && table.rows.len() == 1
                    {
                        table.head = true;
                    }
                } else {
                    self.cell();
                }
            }
            "p" | "div" | "dl" | "dt" | "figure" | "section" | "article" => self.flush(),
            _ => {}
        }
    }

    fn image(&mut self, tag: &str) {
        let alt = attribute(tag, "alt").unwrap_or_default();
        let src = attribute(tag, "src").unwrap_or_default();
        let web = src.starts_with("https://") || src.starts_with("http://");
        if self.table.is_some() || !web {
            return self.text(&alt);
        }
        self.flush();
        let kind = Kind::Image {
            src,
            alt: alt.trim().to_string(),
        };
        self.push(kind, Inline::default());
    }

    fn finish(&mut self) {
        self.table = None;
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(html: &str) -> Vec<(Kind, String)> {
        read(html)
            .into_iter()
            .map(|block| (block.kind, block.words.text))
            .collect()
    }

    #[test]
    fn paragraphs_keep_their_words_and_styles() {
        let blocks =
            read("<p> One\n  <b>two <i>three</i></b> &amp;&nbsp;<code>x</code> </p><p> </p>");
        assert_eq!(blocks.len(), 1);
        let words = &blocks[0].words;
        assert_eq!(words.text, "One two three &\u{a0}x");
        let styled: Vec<_> = words
            .styles
            .iter()
            .map(|(range, style)| (&words.text[range.clone()], *style))
            .collect();
        assert_eq!(
            styled,
            [("two ", BOLD), ("three", BOLD | ITALIC), ("x", MONO)]
        );
    }

    #[test]
    fn links_point_at_their_words() {
        let blocks =
            read("<p>See <a href=\"https://a.example/?b=1&amp;c=>\">this <b>page</b></a>.</p>");
        let words = &blocks[0].words;
        assert_eq!(words.text, "See this page.");
        assert_eq!(words.links, [(4..13, "https://a.example/?b=1&c=>".into())]);
        assert!(
            read("<p><a href=\"https://a.example/\"> </a>x</p>")[0]
                .words
                .links
                .is_empty()
        );
    }

    #[test]
    fn lists_count_and_nest() {
        let blocks = read(
            "<ol start=\"3\"><li>a<ul><li>b</li></ul></li><li><p>c</p><p>d</p></li></ol><p>e</p>",
        );
        let seen: Vec<_> = blocks
            .iter()
            .map(|b| (b.words.text.as_str(), b.marker.as_deref(), b.indent))
            .collect();
        assert_eq!(
            seen,
            [
                ("a", Some("3."), 1),
                ("b", Some("•"), 2),
                ("c", Some("4."), 1),
                ("d", None, 1),
                ("e", None, 0),
            ]
        );
    }

    #[test]
    fn pictures_code_quotes_and_rules() {
        let html = "<figure><img src=\"https://a.example/p.png\" alt=\"A &lt;p&gt;\"><figcaption>Cap</figcaption></figure>\
                    <pre><code>a\n  b</code></pre><blockquote><p>q</p></blockquote><hr><h2>H</h2>x<br>y\
                    <img src=\"data:x\" alt=\"no\">";
        assert_eq!(
            texts(html),
            [
                (
                    Kind::Image {
                        src: "https://a.example/p.png".into(),
                        alt: "A <p>".into()
                    },
                    String::new()
                ),
                (Kind::Caption, "Cap".into()),
                (Kind::Code, "a\n  b".into()),
                (Kind::Paragraph, "q".into()),
                (Kind::Rule, String::new()),
                (Kind::Heading(2), "H".into()),
                (Kind::Paragraph, "x\nyno".into()),
            ]
        );
        assert!(read(html)[3].quote);
    }

    #[test]
    fn tables_keep_their_rows() {
        let blocks = read(
            "<table><caption>Sizes</caption><tr><th>A</th><th>B</th></tr>\
             <tr><td><p>1</p><p>2</p></td><td></td></tr></table><p>after</p>",
        );
        assert_eq!(blocks[0].words.text, "Sizes");
        let Kind::Table(rows, head) = &blocks[1].kind else {
            panic!("{blocks:?}");
        };
        let cells: Vec<Vec<_>> = rows
            .iter()
            .map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
            .collect();
        assert_eq!(cells, [vec!["A", "B"], vec!["1\n2", ""]]);
        assert!(*head);
        assert_eq!(blocks[2].words.text, "after");
    }

    #[test]
    fn broken_html_is_read_to_the_end() {
        let parts = [
            "<p>",
            "</p>",
            "<ul>",
            "</li>",
            "<li>",
            "é",
            "<a href='x'>",
            "</a>",
            "<b>",
            "</b>",
            "<table>",
            "<tr>",
            "<td>",
            "</td>",
            "</table>",
            "<caption>",
            "</caption>",
            "<br>",
            "<img src=\"https://x\">",
            "&#x1F600;",
            "&bad;",
            "<",
            " ",
            "<pre>",
            "</pre>",
            "<q>",
        ];
        let mut state = 11u32;
        for _ in 0..4000 {
            let mut html = String::new();
            for _ in 0..14 {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                html.push_str(parts[(state >> 16) as usize % parts.len()]);
            }
            for block in read(&html) {
                let words = &block.words;
                let ranges = words.styles.iter().map(|(range, _)| range);
                for range in ranges.chain(words.links.iter().map(|(range, _)| range)) {
                    assert!(words.text.get(range.clone()).is_some(), "{html}");
                }
            }
        }
    }
}
