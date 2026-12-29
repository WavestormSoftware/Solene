use super::super::testing::*;
use super::*;

const VIEW: ViewId = ViewId::new(4);

fn article(content: &str) -> String {
    let inner = serde_json::json!({
        "title": "A quiet morning", "byline": "R. Writer", "siteName": "Example",
        "published": "2026-12-28T08:00:00Z", "url": "https://example.com/",
        "content": content, "wordCount": 700,
    });
    // As the engine gives it: the script's string, as JSON.
    serde_json::to_string(&inner.to_string()).unwrap()
}

/// Answer the only script that was asked for.
fn script(rt: &mut Rt, json: Option<&str>) {
    let sent = rt.take();
    let request_id = sent
        .iter()
        .find_map(|command| match command {
            EngineCommand::RunScript { request_id, .. } => Some(*request_id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{sent:?}"));
    rt.tell(EngineEvent::ScriptResult {
        request_id,
        view_id: VIEW,
        json: json.map(str::to_string),
        error: String::new(),
    });
    rt.wait();
}

fn url(rt: &Rt) -> String {
    rt.rt.state.browser.active_tab().unwrap().url.clone()
}

fn read(content: &str) -> Rt {
    let mut rt = Rt::with_page(4);
    rt.act("page.reader");
    script(&mut rt, Some(&article(content)));
    rt
}

#[test]
fn an_article_opens_and_its_page_comes_back() {
    let mut rt = read("<p>One <a href=\"https://example.com/next\">link</a></p>");
    assert_eq!(url(&rt), "solene://reader?url=https%3A%2F%2Fexample.com%2F");
    let tab = rt.rt.state.browser.active_tab().unwrap();
    assert_eq!(tab.title, "A quiet morning");
    assert!(rt.shows("reader-0") && rt.shows("reader-1"));
    let shown = &super::reading(&rt.rt.state).unwrap().article;
    assert_eq!(
        (shown.minutes, shown.published.as_str()),
        (4, "28 December 2026")
    );
    rt.act("page.reader");
    assert_eq!(url(&rt), "https://example.com/");
    assert!(!rt.shows("reader-text"));
    // The page was there all the time, so nothing loads.
    let loads = |c: &EngineCommand| matches!(c, EngineCommand::Navigate { .. });
    assert!(!rt.take().iter().any(loads));
}

#[test]
fn a_page_without_an_article_says_so() {
    let mut rt = Rt::with_page(4);
    for answer in [Some("null"), Some("\"{}\""), Some("\"nonsense"), None] {
        rt.act("page.reader");
        script(&mut rt, answer);
        assert_eq!(url(&rt), "https://example.com/");
    }
    assert_eq!(rt.notices(), ["There is no article on this page"]);
}

#[test]
fn an_answer_that_comes_too_late_changes_nothing() {
    let mut rt = Rt::with_page(4);
    rt.act("page.reader");
    rt.change(|s, _| s.browser.active_tab_mut().unwrap().url = "https://example.com/b".into());
    script(&mut rt, Some(&article("<p>One</p>")));
    assert_eq!(url(&rt), "https://example.com/b");
}

#[test]
fn only_pages_that_look_like_one_offer_it() {
    let mut rt = Rt::with_page(4);
    let finished = || EngineEvent::LoadFinished {
        view_id: VIEW,
        url: "https://example.com/".into(),
    };
    rt.tell(finished());
    rt.poll_at(0.0);
    assert!(!available(&rt.rt.state));
    script(&mut rt, Some("true"));
    assert!(available(&rt.rt.state));
    rt.tell(EngineEvent::LoadStarted {
        view_id: VIEW,
        url: "https://example.com/x".into(),
    });
    assert!(!available(&rt.rt.state));
    rt.tell(finished());
    rt.poll_at(0.0);
    script(&mut rt, Some("false"));
    assert!(!available(&rt.rt.state));
}

#[test]
fn pictures_come_a_few_at_a_time_and_only_over_a_safe_line() {
    let many: String = (0..6)
        .map(|n| format!("<img src=\"https://example.com/{n}.png\" alt=\"n{n}\">"))
        .collect();
    let mut rt = read(&format!("{many}<img src=\"http://example.com/open.png\">"));
    let fetches = |rt: &mut Rt| -> Vec<_> {
        let sent = rt.take().into_iter().filter_map(|command| match command {
            EngineCommand::Fetch {
                request_id, url, ..
            } => Some((request_id, url)),
            _ => None,
        });
        sent.collect()
    };
    let first = fetches(&mut rt);
    assert_eq!(first.len(), AT_ONCE);
    let png = rune::ClipboardImage::from_rgba(20, 10, &[200; 800]).unwrap();
    let answer = |rt: &mut Rt, request_id, status, bytes: &[u8]| {
        rt.tell(EngineEvent::Fetched {
            request_id,
            status,
            bytes: bytes.to_vec(),
            error: String::new(),
        });
        rt.wait();
    };
    answer(&mut rt, first[0].0, 200, png.png());
    answer(&mut rt, first[1].0, 404, png.png());
    answer(&mut rt, first[2].0, 200, b"no picture");
    let reading = super::reading(&rt.rt.state).unwrap();
    let ready = |n: usize| matches!(reading.pictures[&first[n].1], Picture::Ready(_, w, h) if (w, h) == (20.0, 10.0));
    assert_eq!([ready(0), ready(1), ready(2)], [true, false, false]);
    let next = fetches(&mut rt);
    assert_eq!(next.len(), 2);
    assert!(
        first
            .iter()
            .chain(&next)
            .all(|(_, url)| url.starts_with("https://"))
    );
}

#[test]
fn links_lead_out_of_the_reader() {
    let mut rt = read("<p>One</p>");
    rt.change(|s, tx| follow(s, "javascript:alert(1)", tx));
    assert!(url(&rt).starts_with(PREFIX));
    rt.change(|s, tx| follow(s, "https://example.com/next", tx));
    assert_eq!(url(&rt), "https://example.com/next");
}

#[test]
fn zoom_and_the_panel_change_the_text() {
    let mut rt = read("<p>One</p>");
    let size = |rt: &Rt| rt.rt.state.config.int("pages.reader_size");
    rt.act("zoom.in");
    rt.act("zoom.in");
    assert_eq!(size(&rt), 21);
    rt.act("zoom.reset");
    assert_eq!(size(&rt), 19);
    rt.click("reader-look");
    rt.click("reader-font-sans");
    assert_eq!(rt.rt.state.config.text("pages.reader_font"), "sans");
    rt.click("reader-paper-sepia");
    assert_eq!(rt.rt.state.parts.tools.reader.paper, Paper::Sepia);
    assert!(rt.shows("reader-look-panel"));
}

#[test]
fn an_article_that_is_gone_leads_to_its_page() {
    let mut rt = Rt::new();
    rt.change(|s, _| s.navigate_active("solene://reader?url=https%3A%2F%2Fexample.com%2Fa"));
    rt.click("tools-open-page");
    assert_eq!(url(&rt), "https://example.com/a");
}
