//! Every control writes the file, and the file wins.

use std::path::PathBuf;

use rune::{Env, KeyEvent, Mods, Runtime};
use solene_core::{AppearanceMode, ConfigStore, Density, SidebarSide, keys};

use super::*;
use crate::state::next_test_id;
use crate::state::tests::fake_state;

struct Dir(PathBuf);

impl Dir {
    fn new(contents: &str) -> Self {
        let name = format!("solene-settings-{}-{}", std::process::id(), next_test_id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(path.join("themes")).unwrap();
        std::fs::write(path.join("solene.toml"), contents).unwrap();
        Self(path)
    }
    fn file(&self) -> PathBuf {
        self.0.join("solene.toml")
    }
    fn theme(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(format!("themes/{name}.toml")), text).unwrap();
    }
    fn theme_text(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(format!("themes/{name}.toml"))).unwrap_or_default()
    }
    fn saved(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Page {
    rt: Runtime<Shell>,
    t: f64,
}

impl Page {
    fn new(dir: &Dir, section: &str, size: (f32, f32)) -> Self {
        let mut s = fake_state().0;
        s.config_store = ConfigStore::new(dir.file());
        s.config = s.config_store.config().clone();
        s.reload_config_from_disk();
        scene(&mut s, section);
        let mut rt = Runtime::new(
            Shell::from(s),
            crate::shell::view,
            size,
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.on_key = Some(crate::shell::key);
        let mut page = Self { rt, t: 0.0 };
        page.run();
        page
    }
    fn run(&mut self) {
        for _ in 0..6 {
            self.t += 0.1;
            self.rt.frame(self.t);
        }
    }
    fn click(&mut self, key: &str) {
        assert!(self.rt.find(key).is_some(), "no {key}");
        self.rt.click(key);
        self.run();
    }
    fn go(&mut self, section: &str) {
        self.click(&format!("settings-nav-{section}"));
    }
    fn press(&mut self, key: Key, ctrl: bool) {
        self.rt.key(KeyEvent {
            key,
            mods: Mods {
                ctrl,
                ..Mods::default()
            },
        });
        self.run();
    }
    fn config(&self) -> &solene_core::Config {
        &self.rt.state.config
    }
}

const SHARP: &str = "dark = true\nsquare = true\nuppercase_mono = true\ngrid_lines = true\n";
const TALL: (f32, f32) = (1280.0, 2600.0);

#[test]
fn every_section_draws_and_is_accessible() {
    for theme in ["neutral", "sharp"] {
        let dir = Dir::new(&format!("[appearance]\ntheme = \"{theme}\"\n"));
        dir.theme("sharp", SHARP);
        let mut page = Page::new(&dir, "general", TALL);
        for section in Section::ALL {
            page.go(section.id());
            let scroll = format!("settings-scroll-{}", section.id());
            assert!(page.rt.find(&scroll).is_some(), "{scroll}");
            let issues: Vec<_> = page
                .rt
                .a11y_audit_with(&rune::A11yAuditOptions::all())
                .into_iter()
                .filter(|issue| {
                    issue
                        .key
                        .as_deref()
                        .is_some_and(|key| key.starts_with("settings-"))
                })
                .collect();
            assert!(issues.is_empty(), "{theme} {section:?}: {issues:#?}");
        }
    }
}

#[test]
fn every_setting_has_a_place_in_its_section() {
    // Some settings go with one kind of colors and some with the other.
    let with_full = without_a_place("full");
    let mut missing = without_a_place("subtle");
    missing.retain(|key| with_full.contains(key));
    assert!(missing.is_empty(), "{missing:?}");
}

/// Several sections have rows made by hand, which a new setting can miss.
fn without_a_place(site_colors: &str) -> Vec<&'static str> {
    // What a setting needs before it does anything.
    let dir = Dir::new(&format!(
        "[appearance]\nsite_colors = \"{site_colors}\"\ntransparency = \"subtle\"\n[start]\nbackground = \"image\"\n\
         [privacy]\ndns = \"custom\"\n[network]\nproxy = \"manual\"\n",
    ));
    let mut page = Page::new(&dir, "general", TALL);
    assert!(page.rt.state.config_store.last_error().is_none());
    let mut missing = Vec::new();
    for section in Section::ALL {
        page.go(section.id());
        let tree = page.rt.accessibility_tree();
        let words: Vec<&str> = tree
            .nodes
            .iter()
            .flat_map(|(_, node)| [node.label(), node.value()])
            .flatten()
            .collect();
        for setting in SETTINGS.iter().filter(|one| one.section == *section) {
            let there = match setting.key {
                // Cards, and buttons to drag.
                "appearance.mode" => page.rt.find("settings-mode-dark").is_some(),
                "appearance.theme" => page.rt.find("settings-theme-neutral").is_some(),
                "toolbar.left" | "toolbar.right" => page.rt.find("toolbar-editor").is_some(),
                // Only there once the blocker told which lists it has.
                "privacy.adblock_lists" | "privacy.adblock_custom" => true,
                _ => words.contains(&setting.label),
            };
            if !there {
                missing.push(setting.key);
            }
        }
    }
    missing
}

#[test]
fn a_small_page_offers_its_sections_in_a_list() {
    let dir = Dir::new("");
    let mut page = Page::new(&dir, "general", (620.0, 480.0));
    assert!(page.rt.find("settings-nav").is_none());
    page.click("settings-sections");
    page.click("settings-sections-option-tabs");
    assert!(page.rt.find("settings-scroll-tabs").is_some());
}

#[test]
fn controls_save_at_once_and_keep_the_comments() {
    let dir = Dir::new(
        "# my own words\n[layout]\nsidebar_width = 240 # wide\n[appearance]\nmode = \"light\" # day\n",
    );
    dir.theme("sharp", SHARP);
    let mut page = Page::new(&dir, "tabs", TALL);
    page.click("set-layout-sidebar-side-right");
    page.click("set-layout-collapsed");
    assert_eq!(page.config().layout.sidebar_side, SidebarSide::Right);
    assert!(page.config().layout.collapsed);
    page.go("appearance");
    page.click("settings-accent-ocean");
    page.click("set-appearance-density-roomy");
    page.click("settings-mode-dark");
    page.click("set-layout-page-card");
    page.click("settings-theme-sharp");
    assert!(page.rt.find("settings-mode-dark").is_none());
    page.go("search");
    page.click("set-search-default");
    page.click("set-search-default-option-kagi");
    page.click("set-search-bangs");
    let config = page.config();
    assert_eq!(config.appearance.accent, "ocean");
    assert_eq!(config.appearance.density, Density::Roomy);
    assert_eq!(config.appearance.mode, AppearanceMode::Dark);
    assert_eq!(config.appearance.theme, "sharp");
    assert_eq!(config.search.default, "kagi");
    assert!(!config.layout.page_card && !config.search.bangs);
    let saved = dir.saved();
    for words in ["# my own words", "# wide", "# day", "theme = \"sharp\""] {
        assert!(saved.contains(words), "{words}: {saved}");
    }
    let again = ConfigStore::new(dir.file());
    assert_eq!(again.config(), page.config());
    assert!(again.last_error().is_none());
}

#[test]
fn one_setting_goes_back_on_its_own() {
    let dir = Dir::new("");
    let mut page = Page::new(&dir, "tabs", TALL);
    assert!(page.rt.find("set-tabs-sleep-reset").is_none());
    page.click("set-tabs-sleep");
    page.click("set-layout-collapsed");
    assert!(
        page.rt.find("set-tabs-sleep-after").is_none(),
        "it does nothing now"
    );
    page.click("set-tabs-sleep-reset");
    assert!(page.config().on("tabs.sleep"));
    assert!(page.config().layout.collapsed);
}

#[test]
fn a_wrong_file_is_named_with_its_line_and_never_overwritten() {
    let dir = Dir::new("[layout]\ntabs = \"vertical\"\n[appearance]\nmode = \"purple\"\n");
    let mut page = Page::new(&dir, "appearance", TALL);
    let named = page
        .rt
        .accessibility_tree()
        .nodes
        .iter()
        .any(|(_, node)| node.label().is_some_and(|text| text.contains("line 4")));
    assert!(named);
    page.click("set-appearance-density-compact");
    assert!(dir.saved().contains("purple"));
}

#[test]
fn a_theme_file_shows_up_and_a_broken_one_says_where() {
    let dir = Dir::new("");
    let file = dir.0.join("themes/midnight.toml");
    std::fs::write(&file, "dark = true\n[colors]\naccent = \"#22aa44\"\n").unwrap();
    let mut page = Page::new(&dir, "appearance", TALL);
    page.click("settings-theme-midnight");
    let green = rune::color::hex("#22aa44").unwrap();
    assert_eq!(page.rt.state.tokens(true).accent, green);
    std::fs::write(&file, "dark = true\n[colors]\nnot_a_color = \"#22aa44\"\n").unwrap();
    page.rt.update(|s, _| {
        s.refresh_themes_from_disk();
    });
    page.run();
    assert!(page.rt.find("settings-error").is_some());
    let error = page.rt.state.theme_error.clone().unwrap();
    assert!(
        error.contains("midnight.toml") && error.contains("line 3"),
        "{error}"
    );
    // The last good version stays.
    assert_eq!(page.rt.state.tokens(true).accent, green);
}

#[test]
fn search_finds_settings_and_shortcuts() {
    let dir = Dir::new("");
    let mut page = Page::new(&dir, "general", TALL);
    page.rt
        .update(|s, _| s.parts.settings.find.text = "hibernate".into());
    page.run();
    page.click("set-tabs-sleep");
    assert!(!page.config().on("tabs.sleep"));
    page.rt
        .update(|s, _| s.parts.settings.find.text = "reader view".into());
    page.run();
    assert!(page.rt.find("shortcut-change-page.reader").is_some());
    page.rt
        .update(|s, _| s.parts.settings.find.text = "xyzzy".into());
    page.run();
    assert!(page.rt.find("shortcut-change-page.reader").is_none());
}

#[test]
fn a_shortcut_is_recorded_by_pressing_it() {
    let dir = Dir::new("# keys\n");
    let mut page = Page::new(&dir, "shortcuts", (1280.0, 5000.0));
    page.click("shortcut-change-tab.new");
    // A plain letter would make typing impossible.
    page.press(Key::Text("b".into()), false);
    assert!(page.rt.find("shortcut-problem").is_some());
    // Ctrl+W doesn't close the tab here, and isn't taken without a question.
    page.press(Key::Command('w'), true);
    assert!(page.config().keys.is_empty());
    assert_eq!(page.rt.state.browser.tabs.len(), 1);
    page.click("shortcut-ask-keep");
    assert!(page.config().keys.is_empty());
    page.click("shortcut-change-tab.new");
    page.press(Key::Command('w'), true);
    page.click("shortcut-ask-replace");
    let owner = |page: &Page, chord| keys::action_for(page.config(), chord);
    assert_eq!(owner(&page, "ctrl+w").as_deref(), Some("tab.new"));
    assert_eq!(owner(&page, "ctrl+t"), None);
    assert!(dir.saved().contains("# keys"));
    assert_eq!(ConfigStore::new(dir.file()).config(), page.config());
    // One action goes back, and with it the one it took the keys from.
    page.click("shortcut-reset-tab.new");
    assert_eq!(owner(&page, "ctrl+t").as_deref(), Some("tab.new"));
    assert_eq!(owner(&page, "ctrl+w").as_deref(), Some("tab.close"));
    page.click("shortcut-change-page.reader");
    page.press(Key::Backspace, false);
    assert_eq!(owner(&page, "f9"), None);
    page.click("shortcuts-reset");
    assert!(page.config().keys.is_empty());
    page.click("shortcut-change-tab.new");
    page.press(Key::Escape, false);
    assert!(page.rt.find("shortcut-recorder").is_none());
}

#[test]
fn toolbar_buttons_move_by_hand_and_by_keyboard() {
    let dir = Dir::new("");
    let mut page = Page::new(&dir, "toolbar", TALL);
    let right = |page: &Page| page.config().toolbar.right.join(" ");
    let left = |page: &Page| page.config().toolbar.left.join(" ");
    // From the shelf to the front of the right side.
    let from = page.rt.find("toolbar-chip-home").unwrap();
    let to = page.rt.find("toolbar-chip-extensions").unwrap();
    page.rt.pointer_move(from.0, from.1);
    page.rt.pointer_down(from.0, from.1);
    page.rt.pointer_move(from.0 + 10.0, from.1 - 10.0);
    page.rt.pointer_move(to.0, to.1);
    page.run();
    assert!(
        !right(&page).contains("home"),
        "not before the button is up"
    );
    page.rt.pointer_up(to.0, to.1);
    page.run();
    assert_eq!(right(&page), "home extensions downloads menu");
    page.rt.update(|_, tx| tx.focus("toolbar-chip-home", true));
    page.run();
    page.press(Key::Right, false);
    assert_eq!(right(&page), "extensions home downloads menu");
    page.press(Key::Up, false);
    assert_eq!(left(&page), "sidebar back forward reload home");
    page.press(Key::Delete, false);
    assert_eq!(left(&page), "sidebar back forward reload");
    // Without the menu there would be no way back.
    page.rt.update(|_, tx| tx.focus("toolbar-chip-menu", true));
    page.run();
    page.press(Key::Delete, false);
    assert_eq!(right(&page), "extensions downloads menu");
}

#[test]
fn the_overview_opens_and_closes() {
    let dir = Dir::new("");
    let mut page = Page::new(&dir, "general", (1280.0, 800.0));
    page.press(Key::Command('/'), true);
    assert!(page.rt.find("shortcuts").is_some());
    page.press(Key::Escape, false);
    assert!(!page.rt.state.parts.settings.overview);
}

#[test]
fn the_transparency_setting_makes_the_window_see_through() {
    let dir = Dir::new("");
    let mut page = Page::new(&dir, "appearance", TALL);
    assert_eq!(page.rt.state.tokens(true).shell_alpha, 1.0);
    page.click("set-appearance-transparency-strong");
    let strong = page.rt.state.tokens(true).shell_alpha;
    page.click("set-appearance-transparency-subtle");
    let subtle = page.rt.state.tokens(true).shell_alpha;
    assert!(strong < subtle && subtle < 1.0, "{strong} {subtle}");
    page.click("set-appearance-transparency-off");
    assert_eq!(page.rt.state.tokens(true).shell_alpha, 1.0);
}

/// A color as the whole window uses it.
fn used(page: &Page, field: &str) -> rune::Color {
    *page.rt.state.tokens(true).color_mut(field).unwrap()
}

fn hex(text: &str) -> rune::Color {
    rune::color::hex(text).unwrap()
}

fn write_color(page: &mut Page, text: &str) {
    page.rt.update(|s, _| {
        s.popover.as_ref().expect("the chooser is open");
    });
    page.click("theme-picker-hex");
    page.press(Key::Command('a'), true);
    page.press(Key::Text(text.into()), false);
    page.run();
}

const LONG: (f32, f32) = (1280.0, 5200.0);

#[test]
fn a_theme_is_made_from_nothing() {
    let dir = Dir::new("# mine\n");
    let mut page = Page::new(&dir, "themes", LONG);
    assert!(page.rt.find("theme-name").is_none());
    page.click("theme-new");
    assert_eq!(page.config().appearance.theme, "My theme");
    assert!(dir.saved().contains("# mine"));
    page.click("theme-color-window-bg");
    write_color(&mut page, "#102040");
    // The toolbar follows, and the file has only what was chosen.
    assert_eq!(used(&page, "toolbar_bg"), hex("#102040"));
    page.press(Key::Escape, false);
    assert!(page.rt.find("theme-picker-hex").is_none());
    page.click("theme-capitals");
    page.click("theme-square");
    page.click("theme-grid");
    page.run();
    let text = dir.theme_text("My theme");
    for line in [
        "window_bg = \"#102040\"",
        "square = true",
        "uppercase_mono = true",
        "grid_lines = true",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    assert!(!text.contains("toolbar_bg"), "{text}");
    // Corners do nothing in a square theme.
    assert!(page.rt.find("theme-radius-card").is_none());
}

#[test]
fn every_color_can_be_chosen_and_taken_back() {
    let dir = Dir::new("[appearance]\ntheme = \"one\"\n");
    dir.theme("one", "# keep me\ndark = true\n");
    let mut page = Page::new(&dir, "themes", LONG);
    page.click("theme-more");
    // These two draw nothing of their own.
    let idle = ["sidebar_border", "page_card_border"];
    for field in solene_core::THEME_COLOR_FIELDS {
        let key = format!("theme-color-{}", field.replace('_', "-"));
        assert_ne!(page.rt.find(&key).is_some(), idle.contains(field), "{key}");
        page.rt
            .update(|s, _| creator::set_color(s, field, "#4a3c9f".to_string()));
        assert_eq!(used(&page, field), hex("#4a3c9f"), "{field}");
    }
    page.run();
    for field in ["divider", "raised"] {
        page.click(&format!("theme-color-{field}-reset"));
        assert!(!dir.theme_text("one").contains(field));
    }
    // A see-through color stays see-through.
    page.click("theme-color-divider");
    write_color(&mut page, "#ff0000");
    page.press(Key::Escape, false);
    assert!(dir.theme_text("one").contains("divider = \"#ff000017\""));
    assert!(dir.theme_text("one").contains("# keep me"));
}

#[test]
fn undo_takes_back_one_step_at_a_time() {
    let dir = Dir::new("[appearance]\ntheme = \"one\"\n");
    dir.theme("one", "dark = true\n");
    let mut page = Page::new(&dir, "themes", LONG);
    page.click("theme-color-accent");
    write_color(&mut page, "#00ff00");
    page.press(Key::Escape, false);
    page.click("theme-square");
    page.click("theme-undo");
    assert!(!page.rt.state.tokens(true).square);
    assert_eq!(used(&page, "accent"), hex("#00ff00"));
    page.click("theme-undo");
    assert_eq!(used(&page, "accent"), ThemeTokens::neutral_dark().accent);
    page.run();
    assert!(!dir.theme_text("one").contains("accent"));
}

#[test]
fn faint_text_is_named_and_mended() {
    let dir = Dir::new("[appearance]\ntheme = \"one\"\n");
    dir.theme(
        "one",
        "dark = false\n[colors]\nwindow_bg = \"#101010\"\npage_card_bg = \"#202020\"\naccent = \"#252525\"\n",
    );
    let mut page = Page::new(&dir, "themes", LONG);
    page.click("theme-readable");
    assert!(page.rt.find("theme-warning").is_none());
    let t = page.rt.state.tokens(false);
    assert!(crate::theme::faint(&t).is_empty());
    page.click("theme-undo");
    assert!(page.rt.find("theme-warning").is_some());
}

#[test]
fn themes_are_renamed_copied_and_deleted() {
    let dir = Dir::new("[appearance]\ntheme = \"one\"\n");
    dir.theme("one", "dark = true\n");
    dir.theme("two", "dark = true\n");
    let mut page = Page::new(&dir, "themes", LONG);
    let name = |page: &mut Page, text: &str| {
        page.click("theme-name");
        page.press(Key::Command('a'), true);
        page.press(Key::Text(text.into()), false);
        page.press(Key::Enter, false);
    };
    for wrong in ["Two", "a/b", "neutral"] {
        name(&mut page, wrong);
        assert_eq!(page.config().appearance.theme, "one", "{wrong}");
    }
    name(&mut page, "Dusk");
    assert_eq!(page.config().appearance.theme, "Dusk");
    assert!(dir.theme_text("one").is_empty() && !dir.theme_text("Dusk").is_empty());
    page.click("theme-duplicate");
    assert_eq!(page.config().appearance.theme, "Dusk copy");
    page.rt.click("theme-delete");
    // At once: the clock of a click isn't the one of the frames here.
    let undo = page.rt.state.notices.last().unwrap().action.as_ref();
    let undo = undo.unwrap().run.clone();
    page.run();
    assert_eq!(page.config().appearance.theme, "neutral");
    assert!(dir.theme_text("Dusk copy").is_empty());
    page.rt.update(move |s, tx| undo(s, tx));
    page.run();
    assert_eq!(page.config().appearance.theme, "Dusk copy");
    assert!(!dir.theme_text("Dusk copy").is_empty());
}

#[test]
fn a_change_just_before_the_end_is_kept() {
    let dir = Dir::new("[appearance]\ntheme = \"one\"\n");
    dir.theme("one", "dark = true\n");
    let mut page = Page::new(&dir, "themes", LONG);
    page.rt.click("theme-square");
    assert!(!dir.theme_text("one").contains("square"));
    page.rt.update(|s, _| s.window_closed());
    assert!(dir.theme_text("one").contains("square = true"));
}

#[test]
fn a_dark_page_makes_a_dark_theme() {
    let dir = Dir::new("[appearance]\ntheme = \"one\"\n");
    dir.theme("one", "dark = false\n");
    let mut page = Page::new(&dir, "themes", LONG);
    page.click("theme-color-page-card-bg");
    write_color(&mut page, "#201a30");
    let t = page.rt.state.tokens(false);
    assert!(t.dark && crate::theme::faint(&t).is_empty());
}

/// How far the element that scrolls is from its top.
fn scrolled(page: &Page, key: &str) -> f64 {
    let node = page
        .rt
        .tree
        .iter_nodes()
        .find(|node| node.key.as_deref() == Some(key));
    let id = node.unwrap_or_else(|| panic!("no {key}")).id;
    page.rt
        .core()
        .semantic_view()
        .scroll_state(id)
        .unwrap()
        .offset
}

#[test]
fn the_wheel_scrolls_settings_and_not_the_web_page_behind_them() {
    let dir = Dir::new("");
    for with_view in [false, true] {
        for section in ["appearance", "themes", "privacy", "shortcuts"] {
            let mut page = Page::new(&dir, section, (1000.0, 400.0));
            let s = &mut *page.rt.state;
            let tab = s.browser.active_tab_id().unwrap();
            s.browser.tab_mut(tab).unwrap().view = with_view.then(|| solene_core::ViewId::new(7));
            page.run();
            page.rt.pointer_move(700.0, 250.0);
            page.rt
                .wheel_event(rune::WheelEvent::new(0.0, -120.0).at(700.0, 250.0));
            page.run();
            let key = format!("settings-scroll-{section}");
            assert!(scrolled(&page, &key) > 0.0, "{section} {with_view}");
            assert_eq!(page.rt.state.active_page_view(), None);
        }
    }
}
