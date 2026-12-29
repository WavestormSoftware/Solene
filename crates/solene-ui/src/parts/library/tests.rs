//! What the lists show is what the store holds, and nothing goes for good
//! without a way back or a question.

use rune::{Env, KeyEvent, Mods, Runtime};
use solene_engine::EngineCommand;
use solene_store::{ROOT_FOLDER, Transition};

use super::*;
use crate::state::next_test_id;
use crate::state::tests::{CommandLog, fake_state, take_commands};

struct Page {
    rt: Runtime<Shell>,
    log: CommandLog,
    t: f64,
    /// Frames without a window run through every timer, so a notice is
    /// gone by the next one. This is the newest there was.
    last: Option<(String, Option<std::rc::Rc<dyn Fn(&mut State, &mut Tx)>>)>,
}

impl Page {
    fn new(set_up: impl FnOnce(&mut State)) -> Self {
        let (mut s, log, _) = fake_state();
        set_up(&mut s);
        let mut rt = Runtime::new(
            Shell::from(s),
            crate::shell::view,
            (1280.0, 1400.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.on_key = Some(crate::shell::key);
        let mut page = Self {
            rt,
            log,
            t: 0.0,
            last: None,
        };
        page.run();
        page
    }
    fn note(&mut self) {
        if let Some(notice) = self.rt.state.notices.last() {
            let action = notice.action.as_ref();
            self.last = Some((
                notice.text.clone(),
                action.map(|action| std::rc::Rc::clone(&action.run)),
            ));
        }
    }
    fn run(&mut self) {
        self.note();
        for _ in 0..6 {
            self.t += 0.01;
            self.rt.frame(self.t);
            self.note();
        }
        self.t += 0.5;
        self.rt.frame(self.t);
    }
    fn click(&mut self, key: &str) {
        assert!(self.rt.find(key).is_some(), "no {key}");
        self.rt.click(key);
        self.run();
    }
    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }
    fn act(&mut self, action: &'static str) {
        self.rt.update(|s, tx| {
            assert!(crate::state::run_action(s, action, None, tx), "{action}");
        });
        self.run();
    }
    fn press(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.run();
    }
    fn titles(&self, folder: i64) -> Vec<String> {
        let marks = self.rt.state.store.bookmarks().children(folder);
        marks.into_iter().map(|mark| mark.title).collect()
    }
    /// Press the button in the newest notice.
    fn undo(&mut self) {
        let (_, action) = self.last.take().expect("a notice");
        let action = action.expect("a button");
        self.rt.update(move |s, tx| action(s, tx));
        self.run();
    }
}

#[test]
fn history_shows_searches_and_forgets() {
    let mut page = Page::new(history::scene);
    let shown = |page: &Page| -> usize {
        let days = &page.rt.state.parts.library.history.shown.days;
        days.iter().map(|day| day.visits.len()).sum()
    };
    assert_eq!(shown(&page), 6);
    page.rt.update(|s, _| {
        s.parts.library.history.find.text = "ferry".into();
        history::load(s);
    });
    page.run();
    assert_eq!(shown(&page), 1);
    page.rt.update(|s, _| {
        s.parts.library.history.find.clear();
        history::load(s);
    });
    page.run();
    take_commands(&page.log);
    let visit = page.rt.state.parts.library.history.shown.days[0].visits[0].clone();
    let key = format!("visit-{}-{}", visit.time, visit.url);
    page.click(&format!("{key}-menu"));
    page.click(&format!("{key}-site"));
    assert!(page.rt.state.store.history().page(&visit.url).is_none());
    assert_eq!(shown(&page), 5);
    // The engine has a list of its own for visited links.
    assert!(take_commands(&page.log).iter().any(|command| matches!(
        command,
        EngineCommand::HistoryRemove { url, .. } if *url == *visit.url
    )));
}

#[test]
fn coming_back_to_history_shows_what_is_new() {
    let mut page = Page::new(|s| scene_page(s, "history", "History"));
    page.act("bookmarks.open");
    page.rt.update(|s, _| {
        s.store
            .history()
            .record_visit("https://new.example/", "New", Transition::Link);
    });
    page.act("history.open");
    assert_eq!(page.rt.state.parts.library.history.shown.days.len(), 1);
}

#[test]
fn clearing_asks_first_and_reaches_store_and_engine() {
    let mut page = Page::new(history::scene);
    page.act("data.clear");
    assert!(page.has("clear-data"));
    assert!(!page.rt.state.store.history().is_empty(), "only a question");
    page.click("clear-range");
    page.click("clear-range-option-all");
    page.click("clear-start");
    assert!(page.rt.state.store.history().is_empty());
    assert!(
        take_commands(&page.log)
            .iter()
            .any(|command| matches!(command, EngineCommand::ClearData { .. }))
    );
}

#[test]
fn the_star_keeps_a_page_and_lets_it_be_named() {
    let mut page = Page::new(|s| {
        crate::state::reset_browser(s);
        let tab = s.browser.new_tab("https://a.example/", "Page A");
        s.browser.active_tab = Some(tab);
    });
    page.act("bookmark.toggle");
    assert_eq!(page.titles(ROOT_FOLDER), ["Page A"]);
    page.undo(); // "Edit"
    assert!(page.has("bookmark-edit"));
    page.rt
        .update(|s, _| s.parts.library.form = edit::form_named(s, "Better"));
    page.run();
    page.click("bookmark-save");
    assert_eq!(page.titles(ROOT_FOLDER), ["Better"]);
    page.act("bookmark.toggle");
    assert!(page.titles(ROOT_FOLDER).is_empty());
    page.undo();
    assert_eq!(page.titles(ROOT_FOLDER), ["Better"]);
    page.act("bookmark.all");
    assert_eq!(page.titles(ROOT_FOLDER).len(), 2);
}

#[test]
fn a_removed_folder_comes_back_whole_and_in_place() {
    let mut page = Page::new(bookmarks::scene);
    let before = page.titles(ROOT_FOLDER);
    let trips = page.rt.state.store.bookmarks().children(ROOT_FOLDER)[0].id;
    let key = format!("bookmark-{trips}");
    page.click(&format!("{key}-menu"));
    page.click(&format!("{key}-remove"));
    assert_eq!(page.titles(ROOT_FOLDER), before[1..]);
    page.undo();
    assert_eq!(page.titles(ROOT_FOLDER), before);
    let trips = page.rt.state.store.bookmarks().children(ROOT_FOLDER)[0].id;
    assert_eq!(page.titles(trips), ["Ferry timetable", "Tide tables"]);
}

#[test]
fn bookmarks_move_by_hand_into_folders_and_by_keyboard() {
    let mut page = Page::new(bookmarks::scene);
    let all = page.rt.state.store.bookmarks().children(ROOT_FOLDER);
    let key = |at: usize| format!("bookmark-{}", all[at].id);
    let drag = |page: &mut Page, from: &str, to: (f32, f32)| {
        let at = page.rt.find(from).unwrap();
        page.rt.pointer_move(at.0, at.1);
        page.rt.pointer_down(at.0, at.1);
        page.rt.pointer_move(at.0, at.1 + 8.0);
        page.rt.pointer_move(to.0, to.1);
        page.run();
        page.rt.pointer_up(to.0, to.1);
        page.run();
    };
    // Onto the middle of the first folder.
    let folder = page.rt.find(&key(0)).unwrap();
    drag(&mut page, &key(2), folder);
    assert_eq!(page.titles(all[0].id).len(), 3);
    assert_eq!(page.titles(ROOT_FOLDER).len(), 4);
    // The last one between the folders and the rest.
    let near = page.rt.find(&key(3)).unwrap();
    drag(&mut page, &key(4), near);
    assert_eq!(page.titles(ROOT_FOLDER)[2], all[4].title);
    page.rt.update({
        let key = key(4);
        move |_, tx| tx.focus(key, true)
    });
    page.run();
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    page.press(Key::Down, alt);
    assert_eq!(page.titles(ROOT_FOLDER)[3], all[4].title);
    // A click opens a folder, and back leaves it.
    page.click(&key(0));
    assert_eq!(bookmarks::current(&page.rt.state), all[0].id);
    assert!(page.has("bookmarks-top"));
    page.rt.update(|s, _| s.go_back());
    page.run();
    assert_eq!(bookmarks::current(&page.rt.state), ROOT_FOLDER);
}

#[test]
fn a_bookmarks_file_is_read_once_and_a_wrong_one_named() {
    let name = format!(
        "solene-import-{}-{}.html",
        std::process::id(),
        next_test_id()
    );
    let path = std::env::temp_dir().join(name);
    std::fs::write(
        &path,
        r#"<DL><DT><A HREF="https://example.com/">Example &amp; Co</A>
           <DT><A HREF="https://rust-lang.org/">Rust</A></DL>"#,
    )
    .unwrap();
    let mut page = Page::new(|s| scene_page(s, "bookmarks", "Bookmarks"));
    page.act("bookmarks.import");
    let file = path.clone();
    page.rt.update(|s, _| import::from_file(s, file));
    page.run();
    assert_eq!(page.titles(ROOT_FOLDER), ["Example & Co", "Rust"]);
    assert!(!page.has("import"));
    std::fs::remove_file(&path).unwrap();
    page.rt.update(|s, _| import::from_file(s, path));
    page.run();
    let (text, _) = page.last.unwrap();
    assert!(text.contains("could not be read"), "{text}");
}

#[test]
fn a_private_window_keeps_no_bookmarks() {
    let mut page = Page::new(|s| {
        crate::state::reset_browser(s);
        let tab = s.browser.new_tab("https://a.example/", "Page A");
        s.browser.active_tab = Some(tab);
        s.private_window = true;
    });
    page.act("bookmark.toggle");
    page.act("bookmark.all");
    page.act("bookmarks.import");
    assert!(page.titles(ROOT_FOLDER).is_empty());
    assert!(!page.has("import"));
}

#[test]
fn every_screen_passes_the_accessibility_check() {
    for (name, scene) in SCENES {
        let mut page = Page::new(|_| {});
        page.rt.update(|s, _| scene(s));
        page.run();
        let issues: Vec<_> = page
            .rt
            .a11y_audit_with(&rune::A11yAuditOptions::all())
            .into_iter()
            .filter(|issue| {
                issue.key.as_deref().is_some_and(|key| {
                    ["visit-", "bookmark", "import", "clear", "history"]
                        .iter()
                        .any(|part| key.starts_with(part))
                })
            })
            .collect();
        assert!(issues.is_empty(), "{name}: {issues:#?}");
    }
}
