//! Just enough HTML to colour it: tags, attributes, values, comments and
//! entities. Scripts and styles stay as they are. It never fails; what it
//! can't follow is plain text.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Tag,
    Attribute,
    Value,
    Comment,
    Entity,
    Code,
}

/// Elements whose content is not HTML.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Raw {
    #[default]
    No,
    Script,
    Style,
}

/// Where the reader is, so any row can be coloured without the ones before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Text,
    Comment,
    /// `<!doctype` and `<?xml`, up to the `>`.
    Declaration,
    /// Between the name of a tag and its `>`.
    Tag(Raw),
    Value(Raw, u8),
    Code(Raw),
}

fn starts(text: &[u8], at: usize, word: &[u8]) -> bool {
    text.get(at..at + word.len())
        .is_some_and(|found| found.eq_ignore_ascii_case(word))
}

fn find(text: &[u8], from: usize, what: u8) -> Option<usize> {
    text[from..]
        .iter()
        .position(|b| *b == what)
        .map(|n| from + n)
}

/// Where to end a piece so that no mark which changes the mode is halved.
pub(super) fn cut(text: &str, to: usize) -> usize {
    let marks: [&[u8]; 6] = [
        b"<!--",
        b"-->",
        b"</script",
        b"</style",
        b"<script",
        b"<style",
    ];
    let bytes = text.as_bytes();
    let split = (to.saturating_sub(7)..to).find(|at| {
        let halved = |mark: &&[u8]| at + mark.len() > to && starts(bytes, *at, mark);
        marks.iter().any(halved) || (at + 1 == to && bytes[*at] == b'<')
    });
    split.unwrap_or(to)
}

/// Read one piece of text and give the mode after it.
pub(super) fn scan(text: &str, mut mode: Mode, mut emit: impl FnMut(Range<usize>, Kind)) -> Mode {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match mode {
            Mode::Text => match bytes[at] {
                b'<' if starts(bytes, at, b"<!--") => mode = Mode::Comment,
                b'<' if matches!(bytes.get(at + 1), Some(b'!' | b'?')) => {
                    mode = Mode::Declaration;
                }
                b'<' if matches!(bytes.get(at + 1), Some(b'/' | b'a'..=b'z' | b'A'..=b'Z')) => {
                    let name = at + 1 + usize::from(bytes[at + 1] == b'/');
                    let end = bytes[name..]
                        .iter()
                        .position(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'/'))
                        .map_or(bytes.len(), |n| name + n);
                    emit(at..end, Kind::Tag);
                    let raw = match &bytes[at + 1..end] {
                        name if name.eq_ignore_ascii_case(b"script") => Raw::Script,
                        name if name.eq_ignore_ascii_case(b"style") => Raw::Style,
                        _ => Raw::No,
                    };
                    mode = Mode::Tag(raw);
                    at = end;
                }
                b'&' => {
                    let end = bytes[at + 1..]
                        .iter()
                        .position(|b| !b.is_ascii_alphanumeric() && *b != b'#')
                        .map(|n| at + 1 + n)
                        .filter(|end| bytes[*end] == b';' && *end > at + 1);
                    match end {
                        Some(end) => {
                            emit(at..end + 1, Kind::Entity);
                            at = end + 1;
                        }
                        None => at += 1,
                    }
                }
                _ => {
                    at += bytes[at + 1..]
                        .iter()
                        .position(|b| matches!(b, b'<' | b'&'))
                        .map_or(bytes.len() - at, |n| n + 1);
                }
            },
            Mode::Comment => {
                let end = (at..bytes.len()).find(|n| starts(bytes, *n, b"-->"));
                let stop = end.map_or(bytes.len(), |end| end + 3);
                emit(at..stop, Kind::Comment);
                at = stop;
                if end.is_some() {
                    mode = Mode::Text;
                }
            }
            Mode::Declaration => {
                let end = find(bytes, at, b'>');
                let stop = end.map_or(bytes.len(), |end| end + 1);
                emit(at..stop, Kind::Comment);
                at = stop;
                if end.is_some() {
                    mode = Mode::Text;
                }
            }
            Mode::Tag(raw) => match bytes[at] {
                b'>' => {
                    emit(at..at + 1, Kind::Tag);
                    at += 1;
                    mode = match raw {
                        Raw::No => Mode::Text,
                        raw => Mode::Code(raw),
                    };
                }
                b'/' => {
                    emit(at..at + 1, Kind::Tag);
                    at += 1;
                }
                quote @ (b'"' | b'\'') => {
                    emit(at..at + 1, Kind::Value);
                    at += 1;
                    mode = Mode::Value(raw, quote);
                }
                b'=' => {
                    at += 1;
                    let bare = bytes[at..]
                        .iter()
                        .position(|b| b.is_ascii_whitespace() || matches!(b, b'>' | b'"' | b'\''))
                        .unwrap_or(bytes.len() - at);
                    if bare > 0 {
                        emit(at..at + bare, Kind::Value);
                        at += bare;
                    }
                }
                b if b.is_ascii_whitespace() => at += 1,
                _ => {
                    let end = bytes[at..]
                        .iter()
                        .position(|b| {
                            b.is_ascii_whitespace() || matches!(b, b'=' | b'>' | b'/' | b'"')
                        })
                        .map_or(bytes.len(), |n| (at + n).max(at + 1));
                    // A quote inside a name can't end on half a letter.
                    let end = (end..=bytes.len())
                        .find(|end| text.is_char_boundary(*end))
                        .unwrap_or(bytes.len());
                    emit(at..end, Kind::Attribute);
                    at = end;
                }
            },
            Mode::Value(raw, quote) => {
                let end = find(bytes, at, quote);
                let stop = end.map_or(bytes.len(), |end| end + 1);
                emit(at..stop, Kind::Value);
                at = stop;
                if end.is_some() {
                    mode = Mode::Tag(raw);
                }
            }
            Mode::Code(raw) => {
                let close: &[u8] = if raw == Raw::Script {
                    b"</script"
                } else {
                    b"</style"
                };
                let mut end = at;
                loop {
                    match find(bytes, end, b'<') {
                        Some(n) if starts(bytes, n, close) => {
                            end = n;
                            mode = Mode::Text;
                            break;
                        }
                        Some(n) => end = n + 1,
                        None => {
                            end = bytes.len();
                            break;
                        }
                    }
                }
                if end > at {
                    emit(at..end, Kind::Code);
                }
                at = end;
            }
        }
    }
    mode
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<(&str, Kind)> {
        let mut all = Vec::new();
        scan(text, Mode::Text, |range, kind| {
            all.push((&text[range], kind))
        });
        all
    }

    #[test]
    fn a_page_falls_into_parts() {
        use Kind::*;
        assert_eq!(
            read("<!doctype html><a href=\"x>y\" b=c d>1 &amp; 2</a><!-- <i> -->&x"),
            [
                ("<!doctype html>", Comment),
                ("<a", Tag),
                ("href", Attribute),
                ("\"", Value),
                ("x>y\"", Value),
                ("b", Attribute),
                ("c", Value),
                ("d", Attribute),
                (">", Tag),
                ("&amp;", Entity),
                ("</a", Tag),
                (">", Tag),
                ("<!-- <i> -->", Comment),
            ]
        );
        assert_eq!(
            read("<script>if (a<b) '</b>'</SCRIPT>x"),
            [
                ("<script", Tag),
                (">", Tag),
                ("if (a<b) '</b>'", Code),
                ("</SCRIPT", Tag),
                (">", Tag),
            ]
        );
    }

    #[test]
    fn a_cut_gives_the_same_end() {
        let text = "<p title='é ü'>ö<b/>&nbsp;</p><style>a{}</style><br x=\"1\">end <";
        let whole = scan(text, Mode::Text, |_, _| {});
        for at in (1..text.len()).filter(|n| text.is_char_boundary(*n)) {
            let cut = cut(text, at);
            let first = scan(&text[..cut], Mode::Text, |_, _| {});
            assert_eq!(scan(&text[cut..], first, |_, _| {}), whole, "{cut}");
        }
    }

    #[test]
    fn nonsense_is_read_to_the_end() {
        // Every offset must be a real one, and every loop must end.
        let seeds = [
            "<", "é", "\"", "=", "'", "/", ">", "a", "<!--", "&", "<script", " ", "-->",
        ];
        let mut state = 7u32;
        for _ in 0..3000 {
            let mut text = String::new();
            for _ in 0..12 {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                text.push_str(seeds[(state >> 16) as usize % seeds.len()]);
            }
            let mut last = 0;
            scan(&text, Mode::Text, |range, _| {
                assert!(range.start >= last && range.end > range.start);
                assert!(text.get(range.clone()).is_some(), "{text:?} {range:?}");
                last = range.end;
            });
        }
    }
}
