use super::super::testing::*;
use super::*;

const VIEW: ViewId = ViewId::new(4);

fn scripts(rt: &mut Rt) -> Vec<(solene_core::RequestId, String)> {
    let sent = rt.take().into_iter().filter_map(|command| match command {
        EngineCommand::RunScript {
            request_id, source, ..
        } => Some((request_id, source)),
        _ => None,
    });
    sent.collect()
}

fn answer(rt: &mut Rt, request_id: solene_core::RequestId, text: &str) {
    rt.tell(EngineEvent::ScriptResult {
        request_id,
        view_id: VIEW,
        json: Some(serde_json::to_string(text).unwrap()),
        error: String::new(),
    });
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("solene-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_page_is_saved_as_html_or_as_text() {
    let folder = folder("save");
    let mut rt = Rt::with_page(4);
    let pick = |rt: &mut Rt, path: &Path| {
        rt.act("page.save");
        rt.rt.resolve_file_dialog(Some(path.into())).unwrap();
        rt.settle();
    };
    let page = folder.join("a.html");
    std::fs::write(&page, "old").unwrap();
    pick(&mut rt, &page);
    let sent = rt.take();
    let [EngineCommand::GetPageSource { request_id, .. }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    rt.tell(EngineEvent::PageSource {
        request_id: *request_id,
        view_id: VIEW,
        url: String::new(),
        source: "<p>new".into(),
    });
    rt.wait();
    assert_eq!(std::fs::read_to_string(&page).unwrap(), "<p>new");

    let text = folder.join("b.TXT");
    pick(&mut rt, &text);
    let asked = scripts(&mut rt);
    answer(&mut rt, asked[0].0, "words");
    rt.wait();
    assert_eq!(std::fs::read_to_string(&text).unwrap(), "words");
    assert_eq!(rt.notices(), ["Saved a.html", "Saved b.TXT"]);
    // No half files are left.
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);

    pick(&mut rt, &folder.join("missing/c.html"));
    let sent = rt.take();
    let [EngineCommand::GetPageSource { request_id, .. }] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    rt.tell(EngineEvent::PageSource {
        request_id: *request_id,
        view_id: VIEW,
        url: String::new(),
        source: String::new(),
    });
    rt.wait();
    assert!(
        rt.notices()
            .last()
            .unwrap()
            .starts_with("The page wasn't saved")
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_dark_site_stays_dark_until_you_say_otherwise() {
    let mut rt = Rt::with_page(4);
    let url = "https://example.com/";
    let own = |rt: &Rt| rt.rt.state.store.sites().get(url, &DARK_MODE);
    let load = |rt: &mut Rt| {
        rt.tell(EngineEvent::LoadFinished {
            view_id: VIEW,
            url: url.into(),
        });
        let asked = scripts(rt);
        asked.iter().filter(|(_, source)| source == DARKEN).count()
    };
    assert_eq!(load(&mut rt), 0);

    rt.act("page.dark");
    let asked = scripts(&mut rt);
    assert_eq!(asked[0].1, DARKEN);
    answer(&mut rt, asked[0].0, "done");
    assert_eq!(own(&rt), Some(true));
    assert_eq!(load(&mut rt), 1);

    rt.act("page.dark");
    let asked = scripts(&mut rt);
    assert_eq!(asked[0].1, LIGHTEN);
    answer(&mut rt, asked[0].0, "done");
    // Back to what every site gets.
    assert_eq!(own(&rt), None);

    // With the setting on, turning it off is what has to be kept.
    rt.change(|s, _| {
        s.config
            .set("pages.force_dark", solene_core::settings::Value::Bool(true));
    });
    assert_eq!(load(&mut rt), 1);
    rt.act("page.dark");
    let asked = scripts(&mut rt);
    answer(&mut rt, asked[0].0, "done");
    assert_eq!(own(&rt), Some(false));
    assert_eq!(load(&mut rt), 0);
}

#[test]
fn a_page_that_is_dark_already_is_left_alone() {
    let mut rt = Rt::with_page(4);
    rt.act("page.dark");
    let asked = scripts(&mut rt);
    answer(&mut rt, asked[0].0, "dark");
    assert_eq!(rt.notices(), ["This page is already dark"]);
    let sites = rt.rt.state.store.sites();
    assert_eq!(sites.get("https://example.com/", &DARK_MODE), None);
}

#[test]
fn picture_in_picture_says_what_went_wrong() {
    let mut rt = Rt::with_page(4);
    rt.act("page.pip");
    let asked = scripts(&mut rt);
    answer(&mut rt, asked[0].0, "none");
    assert_eq!(rt.notices(), ["There is no video on this page"]);
    rt.act("page.pip");
    let asked = scripts(&mut rt);
    answer(&mut rt, asked[0].0, "asked");
    rt.wait();
    let asked = scripts(&mut rt);
    answer(&mut rt, asked[0].0, "yes");
    assert_eq!(rt.notices().len(), 1);
}

#[test]
fn developer_tools_show_the_address_once_they_run() {
    let mut rt = Rt::with_page(4);
    rt.act("page.devtools");
    assert!(!rt.shows("devtools-copy-address"));
    rt.click("devtools-switch");
    let sent = rt.take();
    let [
        EngineCommand::SetDevTools {
            request_id,
            enabled: true,
        },
    ] = sent.as_slice()
    else {
        panic!("{sent:?}");
    };
    rt.tell(EngineEvent::DevTools {
        request_id: *request_id,
        enabled: true,
        port: 6123,
    });
    rt.click("devtools-copy-address");
    assert_eq!(rt.copied(), "localhost:6123");
    rt.click("devtools-switch");
    rt.refuse();
    assert_eq!(rt.notices(), ["The developer tools didn't answer"]);
    // It may still run, so the switch says so.
    assert_eq!(rt.ticked("devtools-switch"), Some(true));
    rt.click("devtools-done");
    assert!(!rt.shows("devtools-dialog"));
}
