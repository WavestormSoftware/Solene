//! The Netscape bookmark file format.

use super::{BookmarkNode, ImportedBookmark};
use solene_core::{attr_value, decode_entities};
use std::fmt::Write;

/// Folders nested deeper than this are flattened.
const MAX_DEPTH: usize = 100;

/// Read bookmarks and folders. Unknown markup is skipped, and a file that is
/// cut off yields what was complete.
pub(super) fn parse(html: &str) -> Vec<ImportedBookmark> {
    // The open folders, outermost first; the bottom entry is the file itself.
    let mut open = vec![ImportedBookmark::default()];
    let mut heading: Option<ImportedBookmark> = None;
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.split_once("-->").map_or("", |(_, after)| after);
            continue;
        }
        let Some(end) = tag_end(rest) else { break };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let name = tag.split(|c: char| c.is_whitespace()).next().unwrap_or("");
        match name.to_ascii_lowercase().as_str() {
            "a" => {
                flush(&mut open, &mut heading);
                let (title, after) = text_until(rest, "</a");
                rest = after;
                let url = attr_value(tag, "href").map(|url| decode_entities(url.trim()));
                let usable = |url: &String| {
                    let scheme = url.split(':').next().unwrap_or("");
                    !url.is_empty() && !scheme.eq_ignore_ascii_case("javascript")
                };
                if let Some(url) = url.filter(usable) {
                    push(
                        &mut open,
                        ImportedBookmark {
                            title,
                            url: Some(url),
                            added: added(tag),
                            children: Vec::new(),
                        },
                    );
                }
            }
            "h3" => {
                let (title, after) = text_until(rest, "</h3");
                rest = after;
                flush(&mut open, &mut heading);
                heading = Some(ImportedBookmark {
                    title,
                    added: added(tag),
                    ..Default::default()
                });
            }
            // The outermost list has no heading and is not a folder.
            "dl" => {
                if open.len() > MAX_DEPTH {
                    flush(&mut open, &mut heading);
                }
                open.extend(heading.take());
            }
            "/dl" => {
                flush(&mut open, &mut heading);
                close(&mut open);
            }
            _ => {}
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    open.pop().map(|file| file.children).unwrap_or_default()
}

fn push(open: &mut [ImportedBookmark], entry: ImportedBookmark) {
    if let Some(folder) = open.last_mut() {
        folder.children.push(entry);
    }
}

/// A heading that no list followed is an empty folder.
fn flush(open: &mut [ImportedBookmark], heading: &mut Option<ImportedBookmark>) {
    if let Some(empty) = heading.take() {
        push(open, empty);
    }
}

fn close(open: &mut Vec<ImportedBookmark>) {
    if open.len() > 1
        && let Some(folder) = open.pop()
    {
        push(open, folder);
    }
}

/// Position of the `>` that ends the tag `html` starts with.
fn tag_end(html: &str) -> Option<usize> {
    let mut quoted = false;
    html.bytes().position(|byte| {
        quoted ^= byte == b'"';
        byte == b'>' && !quoted
    })
}

/// Text up to a closing tag, given in lower case, and what follows the text.
fn text_until<'a>(html: &'a str, closing: &str) -> (String, &'a str) {
    let is_end = |at: usize| {
        let tag = html.as_bytes().get(at..at + closing.len());
        tag.is_some_and(|tag| tag.eq_ignore_ascii_case(closing.as_bytes()))
    };
    let end = html
        .match_indices('<')
        .map(|(at, _)| at)
        .find(|at| is_end(*at))
        .unwrap_or(html.len());
    let mut text = String::new();
    for (index, part) in html[..end].split('<').enumerate() {
        text.push_str(match index {
            0 => part,
            _ => part.split_once('>').map_or("", |(_, after)| after),
        });
    }
    (decode_entities(&text).trim().to_owned(), &html[end..])
}

/// `ADD_DATE` is in seconds.
fn added(tag: &str) -> i64 {
    let seconds = attr_value(tag, "add_date").and_then(|value| value.parse::<i64>().ok());
    seconds.map_or(0, |seconds| seconds.saturating_mul(1000))
}

pub(super) fn write(tree: &[BookmarkNode]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n",
    );
    write_list(&mut out, tree, 0);
    out
}

fn write_list(out: &mut String, nodes: &[BookmarkNode], depth: usize) {
    let indent = "    ".repeat(depth);
    let _ = writeln!(out, "{indent}<DL><p>");
    for BookmarkNode { bookmark, children } in nodes {
        let title = escape(&bookmark.title);
        let added = bookmark.added / 1000;
        if let Some(url) = &bookmark.url {
            let url = escape(url);
            let _ = writeln!(
                out,
                "{indent}    <DT><A HREF=\"{url}\" ADD_DATE=\"{added}\">{title}</A>"
            );
        } else {
            let _ = writeln!(out, "{indent}    <DT><H3 ADD_DATE=\"{added}\">{title}</H3>");
            write_list(out, children, depth + 1);
        }
    }
    let _ = writeln!(out, "{indent}</DL><p>");
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use crate::{ROOT_FOLDER as ROOT, Store};

    const FILE: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<!-- <A HREF="https://comment/">no</A> -->
<TITLE>Bookmarks</TITLE><H1>Menu</H1>
<DL><p>
  <DT><H3 ADD_DATE="1700000000" PERSONAL_TOOLBAR_FOLDER="true">Bar &amp; more</H3>
  <DL><p>
    <DT><a href="https://a/?x=1&amp;y=2" ADD_DATE="1700000001" ICON="data:a>b">A <b>&lt;1&gt;</b></a>
    <DT><H3>Empty</H3>
    <DL><p></DL><p>
  </DL><p>
  <DT><H3>No list</H3>
  <DT><A HREF="javascript:alert(1)">js</A>
  <DT><A HREF="https://top/">Top</A>
</DL>"#;

    #[test]
    fn import_keeps_folders_and_export_reads_back_the_same() {
        let store = Store::in_memory();
        let marks = store.bookmarks();
        assert_eq!(marks.import_html(ROOT, FILE), 2);
        let tree = marks.tree();
        let names = |nodes: &[crate::BookmarkNode]| {
            let titles = nodes.iter().map(|node| node.bookmark.title.clone());
            titles.collect::<Vec<_>>()
        };
        assert_eq!(names(&tree), ["Bar & more", "No list", "Top"]);
        assert_eq!(names(&tree[0].children), ["A <1>", "Empty"]);
        let a = &tree[0].children[0].bookmark;
        assert_eq!(a.url.as_deref(), Some("https://a/?x=1&y=2"));
        assert_eq!(a.added, 1_700_000_001_000);

        assert_eq!(marks.import_html(ROOT, FILE), 0, "second import");
        assert_eq!(marks.tree(), tree);

        let copy = Store::in_memory();
        let html = marks.export_html();
        assert_eq!(copy.bookmarks().import_html(ROOT, &html), 2);
        assert_eq!(copy.bookmarks().export_html(), html);
    }

    #[test]
    fn extreme_nesting_is_flattened() {
        let html = "<DL><H3>f</H3>".repeat(200_000) + "<A HREF=\"https://deep/\">x</A>";
        let store = Store::in_memory();
        store.bookmarks().import_html(ROOT, &html);
        assert!(store.bookmarks().is_bookmarked("https://deep/"));
    }

    #[test]
    fn a_cut_off_file_yields_what_was_there() {
        let store = Store::in_memory();
        for end in 0..FILE.len() {
            store.bookmarks().import_html(ROOT, &FILE[..end]);
        }
        assert!(store.bookmarks().is_bookmarked("https://a/?x=1&y=2"));
    }
}
