use super::super::testing::*;
use super::*;
use solene_core::ViewId;

fn text_of(code: &Code) -> String {
    let mut all = String::new();
    for (n, row) in code.rows.iter().enumerate() {
        if row.line > 0 && n > 0 {
            all.push('\n');
        }
        all.push_str(&code.text[row.start as usize..row.end as usize]);
    }
    all
}

fn open_source(html: &str) -> Rt {
    let mut rt = Rt::with_page(4);
    rt.act("page.source");
    let sent = rt.take();
    let [
        EngineCommand::GetPageSource {
            request_id,
            view_id: ViewId(4),
        },
    ] = sent.as_slice()
    else {
        panic!("{sent:?}");
    };
    rt.tell(EngineEvent::PageSource {
        request_id: *request_id,
        view_id: ViewId(4),
        url: "https://example.com/".into(),
        source: html.into(),
    });
    rt.wait();
    rt
}

#[test]
fn long_lines_are_cut_and_nothing_is_lost() {
    let long = "é<b>".repeat(500);
    let html = format!("<p>\r\n{long}\n\nlast");
    let code = index(html.clone());
    assert_eq!(code.lines, 4);
    assert!(code.rows.len() > 5);
    assert_eq!(text_of(&code), html.replace('\r', ""));
    assert_eq!(index(String::new()).rows.len(), 1);
}

#[test]
fn words_are_found_over_the_cuts() {
    let html = format!("Ab\n{}aB{}", "x".repeat(PIECE - 1), "y".repeat(PIECE));
    let code = index(html);
    let marks = search(&code, "ab");
    assert_eq!(marks.len(), 2);
    assert_eq!((marks[0].row, marks[0].start), (0, 0));
    assert_eq!(marks[1].row, 1);
    assert!(search(&code, "é").is_empty() && search(&code, "").is_empty());
}

#[test]
fn the_source_opens_next_to_its_page() {
    let mut rt = open_source("<h1>Hello</h1>\n<p>hello</p>");
    let tab = rt.rt.state.browser.active_tab().unwrap();
    assert_eq!(tab.url, "solene://source?url=https%3A%2F%2Fexample.com%2F");
    assert_eq!(tab.title, "Source of example.com");
    assert!(rt.shows("source-0") && rt.shows("source-1"));

    // Its text is only in memory, so it isn't kept for the next start.
    let kept = rt.rt.state.session_window();
    assert_eq!(kept.tabs.len(), 1);
    assert_eq!(kept.tabs[0].url, "https://example.com/");

    rt.act("find.open");
    rt.typed("HELLO");
    rt.wait();
    assert_eq!(rt.labels("find-count"), "1 of 2");
    rt.act("find.next");
    assert_eq!(rt.labels("find-count"), "2 of 2");
    rt.act("find.next");
    assert_eq!(rt.labels("find-count"), "1 of 2");
    rt.typed("x");
    rt.wait();
    assert_eq!(rt.labels("find-count"), "No matches");
    // The engine has no part in this.
    assert!(rt.take().is_empty());

    rt.click("source-copy");
    assert_eq!(rt.copied(), "<h1>Hello</h1>\n<p>hello</p>");
}

#[test]
fn a_source_that_is_gone_leads_back_to_its_page() {
    let mut rt = Rt::with_page(4);
    rt.act("page.source");
    rt.refuse();
    assert!(rt.shows("tools-open-page"));
    let mut rt = Rt::new();
    rt.change(|s, _| s.navigate_active("solene://source?url=https%3A%2F%2Fexample.com%2Fa"));
    rt.click("tools-open-page");
    assert_eq!(
        rt.rt.state.browser.active_tab().unwrap().url,
        "https://example.com/a"
    );
    // Only pages on the web, whatever the address says.
    rt.change(|s, _| s.navigate_active("solene://source?url=file%3A%2F%2F%2Fetc%2Fpasswd"));
    assert!(!rt.shows("tools-open-page"));
}

#[test]
fn five_megabytes_are_ready_soon_and_drawn_in_part() {
    let line = "<li class=\"entry\"><a href=\"/wiki/Page\">A page &amp; more</a></li>\n";
    let html = line.repeat(5_000_000 / line.len());
    let begin = std::time::Instant::now();
    let code = index(html);
    let marks = search(&code, "page");
    // Far more than it takes, for a slow machine without optimization.
    assert!(begin.elapsed().as_secs() < 20, "{:?}", begin.elapsed());
    assert_eq!(marks.len(), MOST_MARKS);
    assert!(code.rows.len() > 70_000);
}
