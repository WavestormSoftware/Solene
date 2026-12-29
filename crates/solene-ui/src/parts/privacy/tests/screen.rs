//! The question about other apps and the rows in the settings, by hand.

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use solene_core::Value;

use super::*;

struct Screen {
    rt: Runtime<Shell>,
    now: f64,
}

/// Only the rows, on a tall window.
fn rows(shell: &Shell, cx: &mut Cx<Shell>) -> El {
    let s = shell.window(None);
    let t = s.tokens(true);
    let rows = settings_section(s, &t, cx)
        .unwrap()
        .child(super::super::proxy_section(s, &t));
    rune::col()
        .key(crate::ui::ROOT)
        .overlay_target(crate::ui::ROOT)
        .w_full()
        .h_full()
        .child(rows)
}

impl Screen {
    fn new(s: State, view: fn(&Shell, &mut Cx<Shell>) -> El) -> Self {
        let size = (1000.0, 6000.0);
        let mut screen = Self {
            rt: Runtime::new(Shell::from(s), view, size, Env::new(true, 1.0)),
            now: 0.0,
        };
        screen.frame();
        screen
    }

    fn frame(&mut self) {
        for _ in 0..3 {
            self.now += 0.5;
            let now = self.now;
            self.rt.frame(now);
            self.rt.update(|s, tx| {
                s.finish_poll(now, tx);
            });
        }
        self.rt.frame(self.now);
    }

    fn click(&mut self, key: &str) {
        self.rt.click(key);
        self.frame();
    }

    fn press(&mut self, key: Key) {
        self.rt.key(KeyEvent {
            key,
            mods: Mods::NONE,
        });
        self.frame();
    }

    fn write(&mut self, key: &str, text: &str) {
        self.click(key);
        for letter in text.chars() {
            self.press(Key::Text(letter.to_string()));
        }
    }

    fn shows(&mut self, key: &str) -> bool {
        let tree = self.rt.accessibility_tree();
        let mut nodes = tree.nodes.iter();
        nodes.any(|(_, node)| node.author_id() == Some(key))
    }

    fn with<T>(&mut self, work: impl FnOnce(&mut State) -> T) -> T {
        let mut out = None;
        self.rt.update(|s, _| out = Some(work(s)));
        self.frame();
        out.unwrap()
    }

    fn opened(&mut self) -> Vec<String> {
        self.with(|s| std::mem::take(&mut s.parts.privacy.external.opened))
    }
}

fn on_page() -> Screen {
    let (mut s, _log) = window(&[]);
    let tab = active(&s);
    s.browser.begin_navigation(tab, "https://shop.example/");
    Screen::new(s, crate::shell::view)
}

fn wants(screen: &mut Screen, url: &str) {
    let event = EngineEvent::ExternalLinkRequested {
        view_id: VIEW,
        url: url.into(),
    };
    screen.with(|s| s.handle_engine_event(event));
}

/// Forget that the site has to wait.
fn later(screen: &mut Screen) {
    screen.with(|s| s.parts.privacy.external.forget_waits());
}

const DIALOG: &str = "external-dialog";

#[test]
fn another_app_opens_after_a_yes_and_not_in_a_burst() {
    let mut screen = on_page();
    wants(&mut screen, "mailto:a@b.example");
    assert!(screen.shows(DIALOG) && screen.opened().is_empty());
    wants(&mut screen, "tel:123");
    screen.click("external-open");
    assert!(!screen.shows(DIALOG));
    assert_eq!(screen.opened(), ["mailto:a@b.example"]);
    wants(&mut screen, "mailto:again@b.example");
    assert!(!screen.shows(DIALOG), "asked again at once");
    later(&mut screen);
    wants(&mut screen, "mailto:again@b.example");
    assert!(screen.shows(DIALOG), "one yes is for one link");
    screen.press(Key::Escape);
    assert!(!screen.shows(DIALOG) && screen.opened().is_empty());
    wants(&mut screen, "mailto:again@b.example");
    assert!(!screen.shows(DIALOG));
}

#[test]
fn always_is_for_one_site_and_one_kind_of_link() {
    let mut screen = on_page();
    wants(&mut screen, "mailto:a@b.example");
    screen.click("external-always");
    assert_eq!(screen.opened().len(), 1);
    later(&mut screen);
    wants(&mut screen, "mailto:c@d.example");
    assert!(!screen.shows(DIALOG));
    assert_eq!(screen.opened(), ["mailto:c@d.example"]);
    later(&mut screen);
    wants(&mut screen, "zoommtg://join");
    assert!(screen.shows(DIALOG));
}

#[test]
fn dangerous_and_background_links_never_get_a_question() {
    let mut screen = on_page();
    for url in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        "data:text/html,x",
        "solene://settings",
        "view-source:https://a.example",
        "https://a.example",
        "mailto:a\n--option",
        "--option",
        "",
    ] {
        wants(&mut screen, url);
        assert!(!screen.shows(DIALOG), "{url}");
    }
    let event = EngineEvent::ExternalLinkRequested {
        view_id: ViewId::new(99),
        url: "mailto:a@b.example".into(),
    };
    screen.with(|s| s.handle_engine_event(event));
    assert!(!screen.shows(DIALOG));
    assert!(screen.opened().is_empty());
}

#[test]
fn a_question_leaves_with_its_page() {
    let mut screen = on_page();
    wants(&mut screen, "mailto:a@b.example");
    screen.with(|s| s.handle_engine_event(started("https://other.example/")));
    assert!(!screen.shows(DIALOG));
}

#[test]
fn the_https_warning_has_a_way_on() {
    let (s, log) = window(&[("privacy.https", words("always"))]);
    let mut screen = Screen::new(s, crate::shell::view);
    screen.with(|s| s.navigate_active("http://old.example:8080/"));
    assert!(screen.shows("page-retry"));
    take_commands(&log);
    screen.click("page-continue");
    assert_eq!(
        navigated(&take_commands(&log)),
        ["http://old.example:8080/"]
    );
    assert!(!screen.shows("page-continue"));
}

#[test]
fn fields_are_saved_when_they_are_left() {
    let (s, _log) = window(&[("network.proxy", words("manual"))]);
    let mut screen = Screen::new(s, rows);
    screen.write("privacy-proxy-url", "http://p.example");
    let url = |s: &mut State| s.config.text("network.proxy_url");
    assert_eq!(screen.with(url), "", "not with every key");
    assert!(!screen.shows("privacy-proxy-password"));
    screen.write("privacy-proxy-user", "me");
    assert_eq!(screen.with(url), "http://p.example");
    screen.write("privacy-proxy-password", "hunter2");
    screen.press(Key::Enter);
    assert_eq!(screen.with(|s| s.config.text("network.proxy_user")), "me");
    let password = screen.with(|s| {
        let shown = format!(
            "{:?}",
            s.notices.iter().map(|n| &n.text).collect::<Vec<_>>()
        );
        assert!(!shown.contains("hunter2"));
        let file = std::fs::read_to_string(s.config_store.path()).unwrap();
        assert!(file.contains("p.example") && !file.contains("hunter2"));
        let out = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&out);
        proxy_password(s, move |_, answer| *slot.borrow_mut() = answer.unwrap());
        jobs::finish(s);
        out.take()
    });
    assert_eq!(password.unwrap().expose(), "hunter2");
}

#[test]
fn rows_change_their_setting() {
    let (mut s, _log) = window(&[]);
    s.store
        .sites()
        .set("https://a.example", &solene_store::sites::ZOOM, Some(1.25));
    let dir = Dir::new();
    s.parts
        .privacy
        .shared
        .borrow_mut()
        .blocking
        .open(dir.0.clone());
    start(&mut s);
    let mut screen = Screen::new(s, rows);

    screen.click("privacy-exit-cookies");
    let list = |key: &'static str| move |s: &mut State| s.config.list(key);
    assert_eq!(screen.with(list("privacy.clear_on_exit")), ["cookies"]);
    screen.click("privacy-exit-cookies");
    assert!(screen.with(list("privacy.clear_on_exit")).is_empty());

    screen.click("privacy-history");
    assert!(!screen.with(|s| s.config.on("privacy.history")));
    screen.click("privacy-adblock");
    screen.click("privacy-adblock-option-strict");
    assert_eq!(screen.with(|s| s.config.text("privacy.adblock")), "strict");

    screen.click("privacy-lists");
    screen.click("privacy-list-easylist");
    assert_eq!(screen.with(list("privacy.adblock_lists")), ["-easylist"]);
    let entry = |s: &mut State| {
        let lists = status(s).lists;
        lists
            .into_iter()
            .find(|list| list.id == "easylist")
            .unwrap()
    };
    assert!(!screen.with(entry).enabled);
    screen.click("privacy-list-easylist");
    assert!(screen.with(list("privacy.adblock_lists")).is_empty());

    screen.write("privacy-new-list", "http://x.example/a.txt");
    screen.press(Key::Enter);
    assert!(screen.with(list("privacy.adblock_custom")).is_empty());
    screen.with(|s| {
        s.update_settings(|config| {
            let own = Value::List(vec!["https://x.example/a.txt".into()]);
            config.set("privacy.adblock_custom", own);
        })
    });
    let own = screen.with(|s| status(s).lists.last().unwrap().id.clone());
    screen.click(&format!("privacy-list-{own}"));
    assert!(screen.with(list("privacy.adblock_custom")).is_empty());

    screen.click("privacy-site-https://a.example");
    assert!(screen.with(|s| s.store.sites().list().is_empty()));
}
