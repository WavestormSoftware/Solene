//! What the engine leaves out of a printed page: a choice of pages, and the
//! title, date, address and page number in the margins.

use std::ops::RangeInclusive;

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

/// `1-3, 7`; empty when the text is, and nothing when it is no list of pages.
pub fn page_ranges(text: &str) -> Option<Vec<RangeInclusive<u32>>> {
    let number = |text: &str| text.trim().parse::<u32>().ok().filter(|n| *n > 0);
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| match part.split_once(['-', '–']) {
            Some((from, to)) => {
                let (from, to) = (number(from)?, number(to)?);
                (from <= to).then_some(from..=to)
            }
            None => number(part).map(|n| n..=n),
        })
        .collect()
}

/// Printed in the margins of every page. The page number comes by itself.
#[derive(Clone, Debug, Default)]
pub struct Headers {
    pub title: String,
    pub date: String,
    pub address: String,
    /// In points: how far the text stays from the sides.
    pub side: f32,
}

/// Keep `ranges` (all pages when empty) and add the headers.
pub fn finish(
    file: &[u8],
    ranges: &[RangeInclusive<u32>],
    headers: Option<&Headers>,
) -> Result<Vec<u8>, String> {
    let broken = |error: lopdf::Error| format!("the PDF can't be read: {error}");
    let mut document = Document::load_mem(file).map_err(broken)?;
    let pages = document.get_pages();
    let count = pages.len() as u32;
    let kept = |page: &u32| ranges.is_empty() || ranges.iter().any(|range| range.contains(page));
    if !pages.keys().any(kept) {
        return Err(match count {
            1 => "the page has only one sheet".into(),
            _ => format!("the page has only {count} sheets"),
        });
    }
    if let Some(headers) = headers {
        let font = document.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
            "Encoding" => "WinAnsiEncoding",
        });
        let before = document.add_object(stream(&[Operation::new("q", vec![])])?);
        for (number, page) in pages.iter().filter(|(number, _)| kept(number)) {
            let sheet = format!("{number} / {count}");
            add_headers(&mut document, *page, headers, &sheet, font, before)?;
        }
    }
    let gone: Vec<u32> = pages.keys().copied().filter(|page| !kept(page)).collect();
    if !gone.is_empty() {
        document.delete_pages(&gone);
        document.prune_objects();
    }
    let mut out = Vec::with_capacity(file.len());
    document
        .save_to(&mut out)
        .map_err(|error| error.to_string())?;
    Ok(out)
}

const SIZE: f32 = 8.0;
/// Points from the edge of the paper to the text.
const EDGE: f32 = 12.0;
const FONT: &str = "SoleneHeader";

fn add_headers(
    document: &mut Document,
    page: ObjectId,
    headers: &Headers,
    sheet: &str,
    font: ObjectId,
    before: ObjectId,
) -> Result<(), String> {
    let broken = |error: lopdf::Error| format!("the PDF can't be read: {error}");
    let [left, bottom, right, top] = paper(document, page).ok_or("a sheet has no size")?;
    let side = headers.side.max(EDGE);
    let room = right - left - 2.0 * side;
    let mut operations = vec![
        // Undo what the page did to the canvas.
        Operation::new("Q", vec![]),
        Operation::new("q", vec![]),
        Operation::new("g", vec![0.35.into()]),
    ];
    let mut write = |text: &[u8], x: f32, y: f32| {
        operations.extend([
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec![FONT.into(), SIZE.into()]),
            Operation::new("Td", vec![x.into(), y.into()]),
            Operation::new("Tj", vec![Object::string_literal(text)]),
            Operation::new("ET", vec![]),
        ]);
    };
    // The baselines leave the same white above the top line and below the bottom one.
    let lines = [
        (
            &headers.title,
            headers.date.as_str(),
            top - EDGE - SIZE * 0.72,
        ),
        (&headers.address, sheet, bottom + EDGE),
    ];
    for (start, end, y) in lines {
        let end = win_ansi(end).unwrap_or_default();
        let end_width = width(&end);
        write(&end, right - side - end_width, y);
        if let Some(start) = win_ansi(start) {
            write(
                &shorten(start, room - end_width - 2.0 * SIZE),
                left + side,
                y,
            );
        }
    }
    operations.push(Operation::new("Q", vec![]));
    let after = document.add_object(stream(&operations)?);

    // Pages may share their resources, and one name for one font fits all of them.
    let resources = document
        .get_or_create_resources(page)
        .and_then(Object::as_dict_mut)
        .map_err(broken)?;
    let fonts = match resources.get(b"Font") {
        Ok(Object::Reference(id)) => Some(*id),
        Ok(Object::Dictionary(_)) => None,
        _ => {
            resources.set("Font", Dictionary::new());
            None
        }
    };
    match fonts {
        Some(id) => document.get_dictionary_mut(id),
        None => resources.get_mut(b"Font").and_then(Object::as_dict_mut),
    }
    .map_err(broken)?
    .set(FONT, font);

    let mut contents: Vec<Object> = vec![before.into()];
    contents.extend(
        document
            .get_page_contents(page)
            .into_iter()
            .map(Object::from),
    );
    contents.push(after.into());
    document
        .get_dictionary_mut(page)
        .map_err(broken)?
        .set("Contents", contents);
    Ok(())
}

fn stream(operations: &[Operation]) -> Result<Stream, String> {
    let content = Content {
        operations: operations.to_vec(),
    };
    let bytes = content.encode().map_err(|error| error.to_string())?;
    Ok(Stream::new(Dictionary::new(), bytes))
}

/// The paper of a page, which its parents may say for it.
fn paper(document: &Document, page: ObjectId) -> Option<[f32; 4]> {
    let mut node = document.get_dictionary(page).ok()?;
    // A tree of pages is a few levels deep; a loop in a broken file is not.
    for _ in 0..16 {
        if let Ok(found) = node.get(b"MediaBox") {
            let (_, found) = document.dereference(found).ok()?;
            let sides: Vec<f32> = found
                .as_array()
                .ok()?
                .iter()
                .filter_map(|side| side.as_float().ok())
                .collect();
            return sides.try_into().ok();
        }
        let parent = node.get(b"Parent").and_then(Object::as_reference).ok()?;
        node = document.get_dictionary(parent).ok()?;
    }
    None
}

/// The text in the encoding every reader has a font for. Nothing for a script
/// that is not in it: half a title is worse than none.
fn win_ansi(text: &str) -> Option<Vec<u8>> {
    text.chars()
        .map(|c| match c {
            ' '..='~' | '\u{a1}'..='\u{ff}' => Some(c as u32 as u8),
            '\u{a0}' | '\u{202f}' | '\u{2009}' | '\t' | '\n' => Some(b' '),
            '€' => Some(0x80),
            '…' => Some(0x85),
            '‘' => Some(0x91),
            '’' => Some(0x92),
            '“' => Some(0x93),
            '”' => Some(0x94),
            '•' => Some(0x95),
            '–' | '‑' | '−' => Some(0x96),
            '—' => Some(0x97),
            '™' => Some(0x99),
            _ => None,
        })
        .collect()
}

fn shorten(mut text: Vec<u8>, room: f32) -> Vec<u8> {
    if width(&text) <= room {
        return text;
    }
    while !text.is_empty() && width(&text) + width(&[0x85]) > room {
        text.pop();
    }
    if !text.is_empty() {
        text.truncate(text.trim_ascii_end().len());
        text.push(0x85);
    }
    text
}

/// In points. Letters with an accent count as a wide one, which only makes the
/// line end a little earlier.
fn width(text: &[u8]) -> f32 {
    /// Thousandths of the size, for space to tilde in Helvetica.
    #[rustfmt::skip]
    const WIDTHS: [u16; 95] = [
        278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278,
        556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556,
        1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778,
        667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556,
        333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556,
        556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
    ];
    let total: u32 = text
        .iter()
        .map(|c| match c {
            b' '..=b'~' => u32::from(WIDTHS[usize::from(c - b' ')]),
            0x85 | 0x97 | 0x99 => 1000,
            0x91..=0x95 => 350,
            0xc0..=0xdf => 780,
            _ => 611,
        })
        .sum();
    total as f32 * SIZE / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Like the engine's: the page flips the canvas and leaves it so.
    fn sample(pages: usize) -> Vec<u8> {
        let mut document = Document::with_version("1.4");
        let tree = document.new_object_id();
        let kids: Vec<Object> = (1..=pages)
            .map(|n| {
                let text = format!("1 0 0 -1 0 842 cm % sheet {n}");
                let contents =
                    document.add_object(Stream::new(Dictionary::new(), text.into_bytes()));
                document
                    .add_object(dictionary! {
                        "Type" => "Page", "Parent" => tree, "Contents" => contents,
                        "Resources" => Dictionary::new(),
                    })
                    .into()
            })
            .collect();
        document.objects.insert(
            tree,
            dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => pages as i64,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            }
            .into(),
        );
        let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        document.trailer.set("Root", catalog);
        let mut out = Vec::new();
        document.save_to(&mut out).unwrap();
        out
    }

    fn sheets(file: &[u8]) -> Vec<String> {
        let document = Document::load_mem(file).unwrap();
        let pages = document.get_pages();
        pages
            .values()
            .map(|page| String::from_utf8_lossy(&document.get_page_content(*page)).into_owned())
            .collect()
    }

    #[test]
    fn lists_of_pages_are_read() {
        assert_eq!(page_ranges(""), Some(vec![]));
        assert_eq!(page_ranges(" 1-3 ,7,"), Some(vec![1..=3, 7..=7]));
        assert_eq!(page_ranges("2 – 4"), page_ranges("2-4"));
        for wrong in ["0", "3-1", "a", "1-", "-2", "1;2"] {
            assert_eq!(page_ranges(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_the_chosen_pages_stay() {
        let file = finish(&sample(5), &[2..=3, 5..=9], None).unwrap();
        let sheets = sheets(&file);
        assert_eq!(sheets.len(), 3);
        for (sheet, n) in sheets.iter().zip([2, 3, 5]) {
            assert!(sheet.contains(&format!("sheet {n}")), "{sheet}");
        }
        let error = finish(&sample(2), &page_ranges("4-6").unwrap(), None).unwrap_err();
        assert_eq!(error, "the page has only 2 sheets");
        assert!(finish(b"no PDF", &[], None).is_err());
    }

    #[test]
    fn headers_go_on_every_page_with_the_number_it_had() {
        let headers = Headers {
            title: "A (long) title ".repeat(20),
            date: "Tuesday 29 December".into(),
            address: "https://example.org/".into(),
            side: 36.0,
        };
        let file = finish(&sample(3), &page_ranges("2-3").unwrap(), Some(&headers)).unwrap();
        let sheets = sheets(&file);
        assert!(sheets[0].contains("2 / 3") && sheets[1].contains("3 / 3"));
        for sheet in &sheets {
            assert!(sheet.starts_with("q\n"), "{sheet}");
            let after = sheet.split_once("sheet").unwrap().1;
            assert!(
                after.contains("\nQ\nq"),
                "the canvas is not put back: {sheet}"
            );
            assert!(after.contains("Tuesday 29 December") && after.contains("example.org"));
        }
        let document = Document::load_mem(&file).unwrap();
        for page in document.get_pages().values() {
            let fonts = document.get_page_fonts(*page).unwrap();
            assert!(fonts.contains_key(FONT.as_bytes()));
        }
    }

    #[test]
    fn text_fits_or_is_left_out() {
        assert_eq!(
            win_ansi("Café – 5 €"),
            Some(b"Caf\xe9 \x96 5 \x80".to_vec())
        );
        assert_eq!(win_ansi("日本語"), None);
        let short = shorten(b"a few words here".to_vec(), 40.0);
        assert!(
            short.ends_with(b"\x85") && width(&short) <= 40.0,
            "{short:?}"
        );
        assert_eq!(shorten(b"abc".to_vec(), 40.0), b"abc");
        assert!(shorten(b"abc".to_vec(), 1.0).is_empty());
    }
}
