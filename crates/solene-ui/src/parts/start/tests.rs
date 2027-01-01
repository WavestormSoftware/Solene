use super::light::*;
use super::*;
use crate::theme::{blend, contrast};
use solene_services::sun::{Place as Spot, sky as sky_of};

const SPOTS: [Spot; 4] = [
    Spot {
        latitude: 52.37,
        longitude: 4.9,
    },
    Spot {
        latitude: 0.0,
        longitude: 4.9,
    },
    Spot {
        latitude: -34.0,
        longitude: 18.4,
    },
    Spot {
        latitude: 69.6,
        longitude: 18.9,
    },
];

/// Every ten minutes of a day in each season.
fn moments() -> impl Iterator<Item = (Spot, i64)> {
    SPOTS.into_iter().flat_map(|spot| {
        [20, 80, 172, 265].into_iter().flat_map(move |day| {
            (0..144).map(move |m| (spot, 1_767_225_600 + day * 86_400 + m * 600))
        })
    })
}

#[test]
fn colors_follow_the_time_without_jumps() {
    for (spot, now) in moments() {
        // At the edge of a polar day the arc of the sun starts over.
        if spot.latitude > 60.0 {
            continue;
        }
        let light = |at| Light::new(&sky_of(at, &spot), false);
        let (a, b) = (light(now), light(now + 60));
        for (a, b) in [
            (a.top, b.top),
            (a.middle, b.middle),
            (a.low, b.low),
            (a.sun[1], b.sun[1]),
            (a.mirror[1], b.mirror[1]),
        ] {
            let (a, b) = (a.to_oklab(), b.to_oklab());
            let far = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>().sqrt();
            assert!(far < 0.02, "{spot:?} {now}: {far}");
        }
    }
}

#[test]
fn text_keeps_its_contrast_at_every_hour() {
    let sizes = [
        (480.0, 316.0),
        (1080.0, 750.0),
        (1920.0, 1000.0),
        (3840.0, 2100.0),
    ];
    for (spot, now) in moments() {
        let sky = sky_of(now, &spot);
        for dark in [false, true] {
            let light = Light::new(&sky, dark);
            for (w, h) in sizes {
                let mut place = Place::new(w, h, &sky);
                place.day = (now / 86_400) as u32;
                for y in [h * 0.3, h * 0.5, h * 0.62, h - 60.0, h - 20.0] {
                    let grounds: Vec<_> = (0..=8)
                        .map(|i| sky_at(&light, &place, w * (0.2 + 0.075 * i as f32), y))
                        .collect();
                    let ink = Ink::over(&grounds, true);
                    for ground in grounds {
                        let got = contrast(ink.color, blend(ink.plate, ground));
                        assert!(got >= 4.5, "{now} {w}x{h} y {y} dark {dark}: {got}");
                    }
                }
            }
        }
    }
}

mod keys {
    use super::super::search::FIELD;
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use std::sync::{Arc, Mutex};

    struct Quiet(Arc<Mutex<Vec<solene_engine::EngineCommand>>>);
    impl solene_engine::Engine for Quiet {
        fn capabilities(&self) -> solene_engine::EngineCapabilities {
            solene_engine::EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }
        fn send(
            &self,
            command: solene_engine::EngineCommand,
        ) -> Result<(), solene_engine::EngineError> {
            self.0.lock().unwrap().push(command);
            Ok(())
        }
        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }
        fn set_wake_callback(&self, _: Option<solene_engine::WakeCallback>) {}
        fn shutdown(&self) -> Result<(), solene_engine::EngineError> {
            Ok(())
        }
    }

    thread_local! {
        /// Polls that asked for a new picture of the window.
        pub(super) static POLLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        pub(super) static DRAWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn counted(shell: &mut Shell, t: f64, tx: &mut Tx) -> bool {
        let changed = crate::shell::poll(shell, t, tx);
        POLLS.with(|polls| polls.set(polls.get() + 1));
        DRAWS.with(|draws| draws.set(draws.get() + usize::from(changed)));
        changed
    }

    pub(super) struct Page {
        pub rt: Runtime<Shell>,
        pub sent: Arc<Mutex<Vec<solene_engine::EngineCommand>>>,
        pub t: f64,
    }

    impl Page {
        pub(super) fn new(prepare: impl FnOnce(&mut State)) -> Self {
            let sent = Arc::new(Mutex::new(Vec::new()));
            let mut state = State::for_test(Box::new(Quiet(sent.clone())));
            furnish(&mut state);
            state.parts.start.watch.stop(
                1_775_390_400,
                SPOTS[0],
                solene_services::sun::Zone::fixed(7200),
            );
            prepare(&mut state);
            let app = rune::AppSpec::without_init("t", (1280.0, 800.0), crate::shell::view);
            let mut app = app;
            app.poll = Some(counted);
            app.on_key = Some(crate::shell::key);
            let mut rt = app
                .with_state(Shell::from(state))
                .headless_runtime((1280.0, 800.0), Env::new(true, 1.0));
            rt.frame(0.0);
            let mut page = Self { rt, sent, t: 0.0 };
            page.run(0.2);
            page
        }

        pub(super) fn run(&mut self, seconds: f64) {
            let end = self.t + seconds;
            while self.t < end {
                self.t += 1.0 / 60.0;
                self.rt.frame(self.t);
            }
        }

        pub(super) fn press(&mut self, key: Key) {
            self.press_with(key, Mods::NONE);
        }

        pub(super) fn press_with(&mut self, key: Key, mods: Mods) {
            self.rt.key(KeyEvent { key, mods });
            self.run(0.05);
        }

        pub(super) fn write(&mut self, text: &str) {
            for ch in text.chars() {
                self.press(Key::Text(ch.to_string()));
            }
        }

        pub(super) fn state(&mut self) -> &mut State {
            &mut self.rt.state
        }

        pub(super) fn focused(&self) -> Option<String> {
            let mut all = self.rt.elements().into_iter();
            all.find(|element| element.focused)?.key
        }

        pub(super) fn url(&mut self) -> String {
            self.state().browser.active_tab().unwrap().url.clone()
        }
    }

    #[test]
    fn typing_goes_to_the_field_without_a_click() {
        let mut page = Page::new(|_| {});
        assert_eq!(page.focused().as_deref(), Some(FIELD));
        page.write("al");
        let search = &page.state().parts.start.search;
        assert_eq!(search.edit.text, "almanac.example/");
        assert_eq!((search.edit.anchor, search.edit.focus), (2, 16));
        page.press(Key::Enter);
        assert_eq!(page.url(), "https://almanac.example/");
    }

    #[test]
    fn deleting_stops_the_completion_and_enter_searches() {
        let mut page = Page::new(|_| {});
        page.write("al");
        page.press(Key::Backspace);
        assert_eq!(page.state().parts.start.search.edit.text, "al");
        page.press(Key::Enter);
        assert_eq!(page.url(), "https://duckduckgo.com/?q=al");
    }

    #[test]
    fn bangs_and_sums() {
        let mut page = Page::new(|_| {});
        page.write("!w rust");
        page.press(Key::Enter);
        assert!(page.url().contains("wikipedia.org"), "{}", page.url());
        let mut page = Page::new(|_| {});
        page.write("6*7");
        let rows = &page.state().parts.start.search.rows;
        assert_eq!(rows[0].title, "42");
    }

    #[test]
    fn arrows_choose_and_escape_goes_back_to_the_typed_text() {
        let mut page = Page::new(|_| {});
        page.write("n");
        page.press(Key::Down);
        assert_eq!(page.state().parts.start.search.picked, Some(1));
        page.press(Key::Escape);
        let search = &page.state().parts.start.search;
        assert!(!search.open);
        assert_eq!(search.edit.text, "n");
        page.press(Key::Escape);
        assert_eq!(page.state().parts.start.search.edit.text, "");
    }

    #[test]
    fn an_open_tab_is_switched_to_and_the_blank_one_closes() {
        let mut page = Page::new(|s| {
            let blank = s.browser.active_tab_id().unwrap();
            s.browser.new_tab("https://harbour.example/", "Harbour");
            s.browser.select_tab(blank);
        });
        page.write("harb");
        let rows = page.state().parts.start.search.rows.clone();
        let at = rows
            .iter()
            .position(|row| row.kind == solene_services::omnibox::SuggestionKind::Tab)
            .expect("the open tab is offered");
        for _ in 0..at {
            page.press(Key::Down);
        }
        page.press(Key::Enter);
        assert_eq!(page.url(), "https://harbour.example/");
        assert_eq!(page.state().browser.tabs.len(), 1);
    }

    #[test]
    fn the_address_bar_keeps_the_keyboard_when_the_user_goes_there() {
        let mut page = Page::new(|_| {});
        let ctrl = Mods {
            cmd: true,
            ctrl: true,
            ..Mods::NONE
        };
        page.press_with(Key::Command('l'), ctrl);
        page.run(1.0);
        assert_eq!(page.focused().as_deref(), Some("address-input"));
        page.write("x");
        assert_eq!(page.state().parts.start.search.edit.text, "");
    }

    #[test]
    fn nothing_typed_leaves_the_computer_unless_allowed() {
        let mut page = Page::new(|_| {});
        page.write("secret");
        let asked = |page: &Page| {
            page.sent
                .lock()
                .unwrap()
                .iter()
                .any(|c| matches!(c, solene_engine::EngineCommand::AutocompleteQuery { .. }))
        };
        assert!(!asked(&page));
        let mut page = Page::new(|s| s.config.search.suggestions = true);
        page.write("se");
        assert!(asked(&page));
        let mut page = Page::new(|s| {
            s.config.search.suggestions = true;
            s.set_private_window(true);
        });
        page.write("se");
        assert!(!asked(&page));
    }
}

mod favorites {
    use super::keys::Page;
    use super::*;
    use rune::{Key, Mods};

    fn with_three() -> Page {
        Page::new(|s| {
            for (name, url) in &NAMES[..3] {
                s.store.favorites().add(name, url, None);
            }
        })
    }

    fn names(page: &mut Page) -> Vec<String> {
        let list = page.state().store.favorites().list();
        list.into_iter().map(|entry| entry.title).collect()
    }

    fn id(page: &mut Page, at: usize) -> i64 {
        page.state().store.favorites().list()[at].id
    }

    fn center(page: &Page, key: &str) -> (f32, f32) {
        let mut all = page.rt.elements().into_iter();
        let found = all.find(|e| e.key.as_deref() == Some(key));
        let [x, y, w, h] = found.unwrap_or_else(|| panic!("no {key}")).rect;
        (x + w / 2.0, y + 26.0_f32.min(h / 2.0))
    }

    #[test]
    fn a_click_opens_and_a_drag_moves() {
        let mut page = with_three();
        let first = tiles::key(id(&mut page, 0));
        let third = tiles::key(id(&mut page, 2));
        let (x, y) = center(&page, &first);
        let (to, _) = center(&page, &third);
        page.rt.pointer_move(x, y);
        page.rt.pointer_down(x, y);
        for step in 1..=8 {
            page.rt
                .pointer_move(x + (to - x) * step as f32 / 8.0, y + 3.0);
            page.run(0.02);
        }
        page.rt.pointer_up(to, y + 3.0);
        page.run(0.6);
        assert_eq!(names(&mut page), ["Forge", "Northern News", "Almanac"]);
        assert!(page.state().browser.active_tab().unwrap().is_new_tab());

        let (x, y) = center(&page, &first);
        page.rt.pointer_move(x, y);
        page.rt.pointer_down(x, y);
        page.rt.pointer_up(x, y);
        page.run(0.1);
        assert_eq!(page.url(), "https://almanac.example/");
    }

    #[test]
    fn the_keyboard_can_open_move_and_remove() {
        let mut page = with_three();
        page.press(Key::Tab);
        let first = tiles::key(id(&mut page, 0));
        assert_eq!(page.focused(), Some(first.clone()));
        let shift = Mods {
            shift: true,
            ..Mods::NONE
        };
        page.press_with(Key::Right, shift);
        assert_eq!(names(&mut page), ["Forge", "Almanac", "Northern News"]);
        assert_eq!(page.focused(), Some(first));
        page.press(Key::Delete);
        assert_eq!(names(&mut page), ["Forge", "Northern News"]);
        // Removing can be undone, to the same place.
        assert_eq!(page.state().notices[0].text, "Removed Almanac");
        let undo_key = format!("notice-{}-action", page.state().notices[0].id);
        page.rt.click(&undo_key);
        page.run(0.1);
        assert_eq!(names(&mut page), ["Forge", "Almanac", "Northern News"]);
        // Back in the row, Enter opens the one in focus.
        let last = tiles::key(id(&mut page, 2));
        page.run(0.4);
        // Tab enters the group, the arrows move inside it.
        let ids: Vec<_> = (0..3).map(|at| tiles::key(id(&mut page, at))).collect();
        for _ in 0..40 {
            if page.focused().is_some_and(|key| ids.contains(&key)) {
                break;
            }
            page.press(Key::Tab);
        }
        for _ in 0..3 {
            if page.focused().as_ref() == Some(&last) {
                break;
            }
            page.press(Key::Right);
        }
        assert_eq!(page.focused(), Some(last));
        page.press(Key::Enter);
        assert_eq!(page.url(), "https://northern.example/");
    }

    #[test]
    fn the_form_adds_checks_and_edits() {
        let mut page = with_three();
        let tile = tiles::key(id(&mut page, 0));
        let (x, y) = center(&page, &tile);
        page.rt.pointer_move(x, y);
        page.run(0.4);
        page.rt.click("favorite-add");
        page.run(0.5);
        assert_eq!(page.focused().as_deref(), Some("favorite-address"));
        page.write("not an address");
        page.press(Key::Enter);
        assert_eq!(names(&mut page).len(), 3);
        assert!(page.state().parts.start.tiles.form.as_ref().unwrap().wrong);
        for _ in 0..14 {
            page.press(Key::Backspace);
        }
        page.write("example.org/deep");
        page.press(Key::Enter);
        assert!(page.state().parts.start.tiles.form.is_none());
        let added = page.state().store.favorites().list().pop().unwrap();
        assert_eq!(added.url, "https://example.org/deep");
        assert_eq!(added.title, "example.org");
    }

    #[test]
    fn the_history_only_offers_while_there_is_nothing() {
        let mut page = Page::new(|_| {});
        let offered = page.state().parts.start.tiles.offered.len();
        assert!((2..=4).contains(&offered), "{offered}");
        page.rt.click("favorite-offer-0-add");
        page.run(0.1);
        assert_eq!(names(&mut page).len(), 1);
        assert_eq!(page.state().parts.start.tiles.offered.len(), offered - 1);
        assert!(with_three().state().parts.start.tiles.offered.is_empty());
        let mut private = Page::new(|s| s.set_private_window(true));
        assert!(private.state().parts.start.tiles.offered.is_empty());
    }
}

mod page {
    use super::keys::Page;
    use super::*;
    use rune::Key;

    fn tokens(s: &State, dark: bool) -> ThemeTokens {
        let t = ThemeTokens::neutral_light();
        if dark { s.dark_tokens(&t) } else { t }
    }

    #[test]
    fn the_field_can_be_read_at_every_hour() {
        let mut page = Page::new(|_| {});
        let themes = [false, true].map(|dark| tokens(page.state(), dark));
        for (spot, now) in moments() {
            let sky = sky_of(now, &spot);
            for of_window in [false, true] {
                let light = Light::new(&sky, of_window);
                let mut place = Place::new(1080.0, 750.0, &sky);
                place.day = (now / 86_400) as u32;
                for x in [260.0, 400.0, 540.0, 680.0, 820.0] {
                    let behind = sky_at(&light, &place, x, 297.0);
                    // The page picks one of the two by the light; both must hold
                    // on the grounds they are picked for.
                    let dark = Ink::over(&[behind], true).is_light();
                    let t = &themes[usize::from(dark)];
                    let ground = blend(field::ground(t), behind);
                    for ink in [t.text, t.address_placeholder] {
                        let got = contrast(blend(ink, ground), ground);
                        assert!(got >= 4.5, "{now} dark {dark} of {of_window}: {got}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_square_theme_can_be_read_too() {
        let t = ThemeTokens::sharp();
        let sky = sky_of(1_775_390_400, &SPOTS[0]);
        let place = Place::new(1080.0, 750.0, &sky);
        for y in [297.0, 600.0, 700.0] {
            let behind = wave::at(&place, &t, 540.0, y);
            let ground = blend(field::ground(&t), behind);
            for ink in [t.text, t.address_placeholder] {
                let got = contrast(blend(ink, ground), ground);
                assert!(got >= 4.5, "{y}: {got}");
            }
            let ink = Ink::over(&[behind], true);
            assert!(contrast(ink.color, blend(ink.plate, behind)) >= 4.5);
        }
    }

    /// The window wakes for other things too, such as the settings file. Only
    /// a poll that reports a change draws.
    #[test]
    fn the_page_draws_once_a_minute_and_not_between() {
        let mut page = Page::new(|_| {});
        page.run(2.0);
        let count = |page: &mut Page| {
            super::keys::DRAWS.with(|draws| draws.set(0));
            for _ in 0..240 {
                page.t += 0.25;
                page.rt.frame(page.t);
            }
            super::keys::DRAWS.with(|draws| draws.get())
        };
        assert_eq!(count(&mut page), 0);
        let now = page.state().parts.start.watch.now();
        let zone = solene_services::sun::Zone::fixed(7200);
        page.state()
            .parts
            .start
            .watch
            .stop(now + 60, SPOTS[0], zone);
        assert_eq!(count(&mut page), 1);
    }

    /// Compared with a page of settings, so that what the shell does by itself
    /// doesn't count.
    #[test]
    fn the_page_adds_no_wakes_of_its_own() {
        let polls = |url: Option<&str>| {
            let mut page = Page::new(|s| {
                if let Some(url) = url {
                    s.navigate_active(url);
                }
            });
            page.run(2.0);
            super::keys::POLLS.with(|polls| polls.set(0));
            for _ in 0..240 {
                page.t += 0.25;
                page.rt.frame(page.t);
            }
            super::keys::POLLS.with(|polls| polls.get())
        };
        let (start, other) = (polls(None), polls(Some("solene://settings")));
        assert!(start <= other + 1, "{start} against {other}");
    }

    #[test]
    fn a_private_window_says_what_it_does_and_offers_nothing() {
        let mut page = Page::new(|s| {
            s.set_private_window(true);
            s.store
                .favorites()
                .add("Almanac", "https://almanac.example/", None);
        });
        let keys: Vec<_> = page
            .rt
            .elements()
            .into_iter()
            .filter_map(|e| e.key)
            .collect();
        assert!(keys.iter().any(|key| key == "start-private"));
        assert!(!keys.iter().any(|key| key.starts_with("favorite-")));
        assert!(page.state().parts.start.tiles.offered.is_empty());
    }

    #[test]
    fn the_menu_changes_the_page_and_keeps_it() {
        let mut page = Page::new(|_| {});
        page.rt.click(frame::CUSTOMIZE);
        page.run(0.4);
        page.rt.click("start.clock");
        page.run(0.2);
        assert!(!page.state().config.on("start.clock"));
        // Still open for the next one.
        page.rt.click("start-plain");
        page.run(0.4);
        assert_eq!(page.state().config.text("start.background"), "plain");
        assert!(page.state().parts.start.tiles.menu.is_none());
        assert!(page.rt.find("start-sky").is_none());
        // The keyboard is back in the field.
        page.press(Key::Text("a".to_string()));
        assert_eq!(
            page.state().parts.start.search.edit.text.chars().next(),
            Some('a')
        );
    }

    #[test]
    fn a_picture_loads_aside_and_a_missing_one_says_so() {
        let missing = std::env::temp_dir().join("solene-no-such-picture.png");
        let mut page = Page::new(|s| {
            s.config.set("start.background", "image");
            s.config
                .set("start.image", missing.to_string_lossy().as_ref());
        });
        for _ in 0..100 {
            if page.state().parts.start.image.loaded.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            page.run(0.05);
        }
        page.run(0.1);
        assert!(page.rt.find("start-missing").is_some());
        assert!(page.rt.find("start-sky").is_some());
    }

    #[test]
    fn everything_fits_from_small_to_large() {
        for (w, h) in [(480, 300), (780, 560), (1280, 760), (3600, 2100)] {
            let at = frame::Layout::new(w as f32, h as f32, &frame::Head::full());
            assert!(at.x >= 0.0 && at.x + at.w <= w as f32, "{w}x{h}");
            assert!(at.head >= 0.0 && at.y >= at.head, "{w}x{h}");
            let end = at.tiles + tiles::height(at.rows);
            assert!(end <= h as f32 - 60.0, "{w}x{h}: {end}");
        }
    }
}
