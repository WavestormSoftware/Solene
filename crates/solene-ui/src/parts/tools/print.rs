//! Print a page, or keep it as a PDF.

use std::path::PathBuf;

use rune::{El, FileDialogOptions, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, row};
use solene_core::ViewId;
use solene_engine::{EngineCommand, EngineError, EngineEvent, PrintOptions};
use solene_services::pdf::{self, Headers, page_ranges};
use solene_services::sun::{Zone, date_text};

use super::printer::{self, Printers, Spool};
use super::{calendar, files, jobs, problem, shown_view};
use crate::icons;
use crate::state::{Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, Slide, Tone};

/// Name, the name CUPS uses, and millimeters.
const PAPERS: [(&str, &str, &str, f32, f32); 6] = [
    ("a4", "A4", "A4", 210.0, 297.0),
    ("a3", "A3", "A3", 297.0, 420.0),
    ("a5", "A5", "A5", 148.0, 210.0),
    ("letter", "Letter", "Letter", 215.9, 279.4),
    ("legal", "Legal", "Legal", 215.9, 355.6),
    ("tabloid", "Tabloid", "Tabloid", 279.4, 431.8),
];
const MARGINS: [(&str, &str); 3] = [("normal", "Normal"), ("small", "Small"), ("none", "None")];

pub(super) struct Print {
    open: bool,
    /// The page that asked for it with `window.print()`.
    asked: Option<ViewId>,
    paper: String,
    landscape: bool,
    margin: &'static str,
    scale: i64,
    backgrounds: bool,
    headers: bool,
    pages: TextEdit,
    printers: Printers,
}

impl Default for Print {
    fn default() -> Self {
        Self {
            open: false,
            asked: None,
            paper: usual_paper(&calendar::system_locale()).into(),
            landscape: false,
            margin: "normal",
            scale: 100,
            backgrounds: false,
            headers: true,
            pages: TextEdit::default(),
            printers: Printers::default(),
        }
    }
}

fn usual_paper(locale: &str) -> &'static str {
    const LETTER: [&str; 13] = [
        "US", "CA", "MX", "CO", "VE", "CL", "PH", "GT", "CR", "PA", "DO", "SV", "PR",
    ];
    if LETTER.contains(&calendar::region(locale)) {
        "letter"
    } else {
        "a4"
    }
}

/// What Solene does to the file after the engine.
struct Finish {
    ranges: Vec<std::ops::RangeInclusive<u32>>,
    headers: Option<Headers>,
}

impl Finish {
    fn run(&self, path: &std::path::Path) -> Result<(), String> {
        if self.ranges.is_empty() && self.headers.is_none() {
            return Ok(());
        }
        let finished = std::fs::read(path)
            .map_err(|error| error.to_string())
            .and_then(|file| pdf::finish(&file, &self.ranges, self.headers.as_ref()))
            .and_then(|file| std::fs::write(path, file).map_err(|error| error.to_string()));
        if finished.is_err() {
            // Not what was asked for, so it must not look like it.
            let _ = std::fs::remove_file(path);
        }
        finished
    }
}

impl Print {
    fn paper(&self) -> &'static (&'static str, &'static str, &'static str, f32, f32) {
        PAPERS
            .iter()
            .find(|paper| paper.0 == self.paper)
            .unwrap_or(&PAPERS[0])
    }

    /// In millimeters.
    fn margin(&self) -> f32 {
        match self.margin {
            "none" => 0.0,
            "small" => 8.0,
            _ => 13.0,
        }
    }

    fn options(&self, path: String) -> PrintOptions {
        let margin = self.margin();
        let (_, _, _, paper_width, paper_height) = *self.paper();
        PrintOptions {
            path,
            paper_width,
            paper_height,
            margin_top: margin,
            margin_right: margin,
            margin_bottom: margin,
            margin_left: margin,
            landscape: self.landscape,
            scale: self.scale as f32 / 100.0,
            backgrounds: self.backgrounds,
        }
    }
}

pub(super) fn is_open(s: &State) -> bool {
    s.parts.tools.print.open
}

pub(super) fn event(s: &mut State, event: &EngineEvent) -> bool {
    let EngineEvent::PrintRequested { view_id } = event else {
        return false;
    };
    // Only the page in front may open a dialog, and not over one that is open.
    let wanted = shown_view(s) == Some(*view_id) && !is_open(s);
    if wanted {
        s.parts.tools.print.asked = Some(*view_id);
    }
    wanted
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    let asked = s.parts.tools.print.asked.take();
    if asked.is_some() && asked == shown_view(s) && !is_open(s) {
        start(s, tx);
    }
}

pub(super) fn start(s: &mut State, tx: &mut Tx) {
    if shown_view(s).is_none() {
        return problem(s, "There is no page to print");
    }
    let print = &mut s.parts.tools.print;
    print.open = true;
    print.pages = TextEdit::default();
    tx.focus_when_shown("print-paper", false);
    tx.motion(s.motion().standard());
    jobs::run(s, printer::find, |s, found, _| {
        s.parts.tools.print.printers = found;
    });
    tx.request_poll();
}

pub(super) fn close(s: &mut State, tx: &mut Tx) {
    s.parts.tools.print.open = false;
    s.close_popover(tx);
    tx.focus("page-surface", false);
    tx.motion(s.motion().quick());
}

fn title(s: &State) -> String {
    let title = s.browser.active_tab().map(|tab| tab.title.trim());
    title
        .filter(|title| !title.is_empty())
        .unwrap_or("Page")
        .into()
}

/// Have the engine write the file and finish it, then go on.
fn write(
    s: &mut State,
    path: PathBuf,
    then: impl FnOnce(&mut State, Result<(), String>) + Send + 'static,
) {
    let Some(view_id) = shown_view(s) else { return };
    let Some(name) = path.to_str().map(str::to_string) else {
        return problem(s, "Choose a folder with a plain name");
    };
    let print = &s.parts.tools.print;
    let Some(ranges) = page_ranges(&print.pages.text) else {
        return;
    };
    let options = print.options(name);
    let (now, zone) = (solene_store::now() / 1000, Zone::system());
    // They are printed in the margin, so without one there is no room.
    let headers = (print.headers && print.margin() > 0.0).then(|| Headers {
        title: title(s),
        // A sheet is kept longer than a year, so the date always has one.
        date: date_text(now, 0, &zone),
        address: s
            .browser
            .active_tab()
            .map(|tab| tab.url.clone())
            .unwrap_or_default(),
        side: print.margin() * 72.0 / 25.4,
    });
    let finish = Finish { ranges, headers };
    s.request(
        |request_id| EngineCommand::PrintToPdf {
            request_id,
            view_id,
            options,
        },
        move |s, written| match written {
            Ok(()) => jobs::run(
                s,
                move || finish.run(&path),
                move |s, done, _| then(s, done),
            ),
            Err(error) => then(s, Err(reason(&error))),
        },
    );
}

fn reason(error: &EngineError) -> String {
    match error {
        EngineError::Backend(text) | EngineError::Unsupported(text) if !text.is_empty() => {
            text.clone()
        }
        _ => "the page is gone".into(),
    }
}

fn save(s: &mut State, tx: &mut Tx) {
    if page_ranges(&s.parts.tools.print.pages.text).is_none() {
        return;
    }
    let mut options = FileDialogOptions::new().filter("PDF", &["pdf"]);
    options.title = "Save as PDF".into();
    options.directory = files::downloads(s).filter(|folder| folder.is_dir());
    options.file_name = Some(files::name_of(&title(s), "pdf"));
    let answered = crate::shell::on1(
        |s: &mut State, answer: rune::FileDialogResult, tx: &mut Tx| match answer {
            Ok(Some(path)) => {
                write(s, path.clone(), move |s, result| match result {
                    Ok(()) => files::saved(s, path),
                    Err(error) => problem(s, format!("No PDF: {}", error)),
                });
                close(s, tx);
            }
            Ok(None) => {}
            Err(error) => problem(s, format!("The file dialog didn't open: {error}")),
        },
    );
    tx.save_file(options, answered);
}

fn print(s: &mut State, tx: &mut Tx) {
    let state = &s.parts.tools.print;
    let Some(name) = state.printers.usual.clone() else {
        return;
    };
    if page_ranges(&state.pages.text).is_none() {
        return;
    }
    let (media, title) = (state.paper().2, title(s));
    let spool = match Spool::new() {
        Ok(spool) => spool,
        Err(error) => return problem(s, format!("Nothing was printed: {error}")),
    };
    write(s, spool.file(), move |s, result| {
        if let Err(error) = result {
            return problem(s, format!("Nothing was printed: {error}"));
        }
        let shown = name.clone();
        let work = move || {
            let sent = printer::send(&name, media, &title, &spool.file());
            // `lp` has its own copy now.
            drop(spool);
            sent
        };
        jobs::run(s, work, move |s, sent, _| match sent {
            Ok(()) => s.notify(Notice::new(format!("Sent to {shown}")).icon(&icons::PRINTER)),
            Err(error) => problem(s, format!("Nothing was printed: {error}")),
        });
    });
    close(s, tx);
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    let print = &s.parts.tools.print;
    if !print.open {
        return None;
    }
    let is_open = |key: &str| s.popover.as_deref() == Some(key);
    let papers = PAPERS.iter().map(|paper| (paper.0.into(), paper.1.into()));
    let good = page_ranges(&print.pages.text).is_some();
    let names = &print.printers.names;
    let mut rows = Vec::new();
    if names.len() > 1 {
        rows.push(ui::setting_row(
            t,
            "Printer",
            "",
            ui::select(
                t,
                "print-printer",
                "Printer",
                names
                    .iter()
                    .map(|name| (name.clone(), name.replace('_', " ")))
                    .collect(),
                print.printers.usual.as_deref().unwrap_or(""),
                is_open("print-printer"),
                |s, name, _| s.parts.tools.print.printers.usual = Some(name.into()),
            ),
        ));
    }
    rows.push(ui::setting_row(
        t,
        "Paper",
        "",
        ui::select(
            t,
            "print-paper",
            "Paper",
            papers.collect(),
            print.paper().0,
            is_open("print-paper"),
            |s, paper, _| s.parts.tools.print.paper = paper.into(),
        ),
    ));
    rows.push(ui::setting_row(
        t,
        "Direction",
        "",
        ui::segmented(
            t,
            "print-direction",
            "Direction",
            &[("portrait", "Portrait"), ("landscape", "Landscape")],
            if print.landscape {
                "landscape"
            } else {
                "portrait"
            },
            |s, direction, _| s.parts.tools.print.landscape = direction == "landscape",
        ),
    ));
    rows.push(ui::setting_row(
        t,
        "Margins",
        "",
        ui::segmented(
            t,
            "print-margins",
            "Margins",
            &MARGINS,
            print.margin,
            |s, margin, _| s.parts.tools.print.margin = margin,
        ),
    ));
    rows.push(ui::setting_row(
        t,
        "Scale",
        "",
        ui::slider(
            t,
            "print-scale",
            "Scale",
            Slide {
                value: print.scale,
                min: 25,
                max: 200,
                step: 5,
                unit: "%",
            },
            |s, scale, _| s.parts.tools.print.scale = scale,
        ),
    ));
    let error = (!good).then_some("Write pages as 1-3, 7");
    let pages = Field::new("print-pages", "Pages", &print.pages)
        .hint("All")
        .error(error)
        .build(t, |s| &mut s.parts.tools.print.pages, |_, _| {}, pages_key);
    rows.push(ui::setting_row(
        t,
        "Pages",
        "",
        row().w(150.0).child(pages.w_full()),
    ));
    rows.push(ui::setting_row(
        t,
        "Background colors and images",
        "",
        ui::switch(
            t,
            "print-backgrounds",
            "Background colors and images",
            print.backgrounds,
            |s, on, _| s.parts.tools.print.backgrounds = on,
        ),
    ));
    if print.margin != "none" {
        rows.push(ui::setting_row(
            t,
            "Title, address and page numbers",
            "",
            ui::switch(
                t,
                "print-headers",
                "Title, address and page numbers",
                print.headers,
                |s, on, _| s.parts.tools.print.headers = on,
            ),
        ));
    }
    // What the title, the buttons and the edges leave of the window.
    let [_, y, _, h] = super::area(s);
    let room = (y + h - 200.0).max(96.0);
    let tall = rows.len() as f32 * 54.0;
    let body = col()
        .key("print-options")
        .w_full()
        .max_h(tall.min(room))
        .scroll(ScrollSpec::default())
        .child(ui::group(t, rows));
    let paper = !names.is_empty();
    let mut actions = vec![ui::button(t, "print-cancel", "Cancel", Tone::Quiet, close)];
    let tone = if paper { Tone::Normal } else { Tone::Primary };
    actions.push(ui::button_if(
        t,
        "print-save",
        "Save as PDF",
        tone,
        good,
        save,
    ));
    if paper {
        actions.push(ui::button_if(
            t,
            "print-send",
            "Print",
            Tone::Primary,
            good,
            print_now,
        ));
    }
    Some(ui::dialog(
        t,
        "print-dialog",
        "Print",
        460.0,
        body,
        actions,
        close,
    ))
}

fn print_now(s: &mut State, tx: &mut Tx) {
    print(s, tx);
}

fn pages_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let enter = event.key == Key::Enter;
    if enter {
        if s.parts.tools.print.printers.usual.is_some() {
            print(s, tx);
        } else {
            save(s, tx);
        }
    }
    enter
}

pub(super) fn scene(s: &mut State, printers: &[&str]) {
    super::scene_page(s, 11);
    let print = &mut s.parts.tools.print;
    print.open = true;
    print.paper = "a4".into();
    print.printers = Printers {
        names: printers.iter().map(|name| (*name).into()).collect(),
        usual: printers.first().map(|name| (*name).into()),
    };
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;
    use solene_engine::EngineEvent;

    /// The options that were sent, after telling that the file is written.
    /// The smallest PDF with two pages.
    fn two_sheets() -> String {
        let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<<>>>>";
        let objects = [
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>",
            page,
            page,
        ];
        let mut file = "%PDF-1.4\n".to_string();
        let mut table = "xref\n0 5\n0000000000 65535 f \n".to_string();
        for (n, object) in objects.iter().enumerate() {
            table += &format!("{:010} 00000 n \n", file.len());
            file += &format!("{} 0 obj{object}endobj\n", n + 1);
        }
        let start = file.len();
        file + &table + &format!("trailer<</Size 5/Root 1 0 R>>\nstartxref\n{start}\n%%EOF")
    }

    fn printed(rt: &mut Rt) -> PrintOptions {
        let sent = rt.take();
        let [
            EngineCommand::PrintToPdf {
                request_id,
                options,
                ..
            },
        ] = sent.as_slice()
        else {
            panic!("{sent:?}");
        };
        let _ = std::fs::write(&options.path, two_sheets());
        rt.tell(EngineEvent::Reply {
            request_id: *request_id,
            reply: Ok(solene_engine::EngineReply::Empty),
        });
        rt.wait();
        options.clone()
    }

    #[test]
    fn paper_follows_the_country() {
        assert_eq!(usual_paper("en_US.UTF-8"), "letter");
        assert_eq!(usual_paper("nl_NL.UTF-8"), "a4");
    }

    #[test]
    fn the_page_in_front_can_ask_to_be_printed() {
        let mut rt = Rt::with_page(5);
        for (view, opens) in [(6, false), (5, true)] {
            let view_id = ViewId::new(view);
            rt.tell(EngineEvent::PrintRequested { view_id });
            rt.change(poll);
            rt.wait();
            assert_eq!(rt.shows("print-dialog"), opens);
        }
    }

    #[test]
    fn a_page_is_saved_under_its_title() {
        let mut rt = Rt::with_page(5);
        rt.act("page.print");
        rt.wait();
        assert!(!rt.shows("print-send"));
        rt.click("print-direction-landscape");
        rt.click("print-backgrounds");
        rt.click("print-margins-none");
        assert!(!rt.shows("print-headers"));
        rt.click("print-save");
        // Nothing happens when you leave the file dialog.
        rt.rt.resolve_file_dialog(None).unwrap();
        rt.settle();
        assert!(rt.take().is_empty() && rt.shows("print-dialog"));
        rt.click("print-save");
        rt.rt
            .resolve_file_dialog(Some("/nowhere/Example.pdf".into()))
            .unwrap();
        rt.settle();
        assert!(!rt.shows("print-dialog"));
        let options = printed(&mut rt);
        assert_eq!(options.path, "/nowhere/Example.pdf");
        assert!(options.landscape && options.backgrounds);
        assert_eq!((options.margin_top, options.scale), (0.0, 1.0));
        assert_eq!(rt.notices(), ["Saved Example.pdf"]);
    }

    #[test]
    fn chosen_pages_get_their_headers_after_the_engine() {
        let folder = std::env::temp_dir().join(format!("solene-print-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut rt = Rt::with_page(5);
        for (pages, notice) in [("2", "Saved"), ("7", "No PDF: the page has only 2 sheets")] {
            let path = folder.join(format!("{pages}.pdf"));
            rt.act("page.print");
            rt.wait();
            rt.change(move |s, _| s.parts.tools.print.pages = TextEdit::new(pages));
            rt.click("print-save");
            rt.rt.resolve_file_dialog(Some(path.clone())).unwrap();
            rt.settle();
            printed(&mut rt);
            let last = rt.notices().last().unwrap().to_string();
            assert!(last.starts_with(notice), "{last}");
            let file = std::fs::read(&path).unwrap_or_default();
            let has = |text: &str| file.windows(text.len()).any(|part| part == text.as_bytes());
            assert_eq!(has("2 / 2"), pages == "2");
            assert!(!has("1 / 2"));
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_wrong_list_of_pages_holds_the_buttons() {
        let mut rt = Rt::with_page(5);
        rt.act("page.print");
        rt.wait();
        rt.change(|s, _| s.parts.tools.print.pages = TextEdit::new("3-1"));
        rt.click("print-save");
        assert!(rt.rt.file_dialog().is_none());
        assert!(rt.shows("print-dialog"));

        // What the app's key handler does with Escape.
        rt.change(|s, tx| assert!(super::super::has_keyboard(s) && super::super::dismiss(s, tx)));
        assert!(!rt.shows("print-dialog"));
    }

    #[test]
    fn a_printer_gets_a_file_that_is_gone_afterward() {
        let mut rt = Rt::with_page(5);
        rt.act("page.print");
        rt.wait();
        rt.change(|s, _| {
            s.parts.tools.print.printers = Printers {
                names: vec!["Office".into()],
                usual: Some("Office".into()),
            };
        });
        rt.click("print-send");
        let path = PathBuf::from(printed(&mut rt).path);
        rt.wait();
        assert!(!path.parent().unwrap().exists());
        assert_eq!(rt.notices(), ["Sent to Office"]);

        rt.act("page.print");
        rt.change(print);
        rt.refuse();
        rt.wait();
        assert!(rt.notices()[1].starts_with("Nothing was printed"));
    }
}
