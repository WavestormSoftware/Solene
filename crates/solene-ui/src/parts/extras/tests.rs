use rune::{Env, Key, KeyEvent, Mods, Runtime};
use solene_core::ViewId;
use solene_core::actions::ACTIONS;
use solene_engine::EngineCommand;
use solene_store::{ROOT_FOLDER, Transition};

use super::*;
use crate::state::tests::{CommandLog, fake_state, take_commands};
use crate::state::{GpuDiagnostics, run_action};

struct Page {
    rt: Runtime<Shell>,
    log: CommandLog,
    t: f64,
}

impl Page {
    fn new(set_up: impl FnOnce(&mut State)) -> Self {
        let (mut s, log, _) = fake_state();
        set_up(&mut s);
        let mut rt = Runtime::new(
            Shell::from(s),
            crate::shell::view,
            (1280.0, 900.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.on_key = Some(crate::shell::key);
        let mut page = Self { rt, log, t: 0.0 };
        page.run();
        page
    }
    fn run(&mut self) {
        for _ in 0..4 {
            self.t += 0.02;
            self.rt.frame(self.t);
        }
    }
    fn press(&mut self, key: Key) {
        self.rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        self.run();
    }
    fn act(&mut self, action: &'static str) {
        self.rt.update(|s, tx| {
            assert!(run_action(s, action, None, tx), "{action}");
        });
        self.run();
    }
    fn label(&self, key: &str) -> String {
        let tree = self.rt.accessibility_tree();
        let mut nodes = tree.nodes.iter();
        let node = nodes.find(|(_, node)| node.author_id() == Some(key));
        node.and_then(|(_, node)| node.label())
            .unwrap_or_default()
            .to_string()
    }
}

#[test]
fn every_listed_action_does_something() {
    let mut dead = Vec::new();
    for action in ACTIONS {
        let mut page = Page::new(|s| crate::parts::tools::scene_page(s, 77));
        page.rt.update(|s, tx| {
            if !run_action(s, action.id, None, tx) {
                dead.push(action.id);
            }
        });
    }
    assert!(dead.is_empty(), "nothing handles {dead:?}");
    assert!(crate::parts::toolbar::NOT_YET.is_empty());
}

#[test]
fn the_palette_finds_actions_tabs_settings_and_pages() {
    let mut page = Page::new(|s| {
        crate::parts::tools::scene_page(s, 77);
        s.browser.new_tab("https://ferry.example/", "Ferry times");
        s.store
            .bookmarks()
            .add(ROOT_FOLDER, None, "Ferry map", "https://map.example/");
        let history = s.store.history();
        history.record_visit("https://old.example/", "Ferry prices", Transition::Link);
        history.record_visit("https://map.example/", "Ferry map", Transition::Link);
    });
    page.act("palette.open");
    assert_eq!(page.rt.state.focused_key.as_deref(), Some("palette-input"));
    let ask = |page: &mut Page, words: &'static str| {
        page.rt.update(|s, _| palette::Ui::ask(s, words));
        page.run();
        page.rt.state.parts.extras.palette.titles()
    };
    let all = ask(&mut page, "");
    assert!(all.len() > 60, "{}", all.len());
    assert!(!all.iter().any(|(_, title)| title == "Command palette"));
    let ferry = ask(&mut page, "ferry");
    for wanted in [
        ("Open tabs", "Ferry times"),
        ("Bookmarks", "Ferry map"),
        ("History", "Ferry prices"),
    ] {
        assert!(
            ferry.contains(&(wanted.0, wanted.1.to_string())),
            "{ferry:?}"
        );
    }
    assert_eq!(ferry.len(), 3, "a bookmark is not listed twice");
    assert!(ask(&mut page, "incognito").contains(&("Actions", "New private window".into())));
    let proxy = ask(&mut page, "proxy");
    assert!(proxy.iter().any(|(group, _)| *group == "Settings"));
    page.press(Key::Enter);
    assert!(!palette_is_open(&page.rt.state));
    let url = &page.rt.state.browser.active_tab().unwrap().url;
    assert!(url.starts_with("solene://settings"), "{url}");
}

#[test]
fn tab_search_shows_open_tabs_only() {
    let mut page = Page::new(|s| {
        crate::parts::tools::scene_page(s, 77);
        s.browser.new_tab("https://ferry.example/", "Ferry times");
    });
    page.act("tab.search");
    let titles = page.rt.state.parts.extras.palette.titles();
    assert_eq!(titles.len(), page.rt.state.browser.tabs.len());
    page.rt.update(|s, _| palette::Ui::ask(s, "ferry"));
    page.press(Key::Enter);
    assert_eq!(
        page.rt.state.browser.active_tab().unwrap().title,
        "Ferry times"
    );
}

#[test]
fn the_palette_moves_round_and_gives_the_keyboard_back() {
    let mut page = Page::new(|s| crate::parts::tools::scene_page(s, 77));
    page.rt.update(|_, tx| tx.focus("page-surface", true));
    page.run();
    page.act("palette.open");
    page.press(Key::Up);
    let last = page.rt.state.parts.extras.palette.titles().len() - 1;
    let key = format!("palette-item-{last}");
    let (_, y) = page.rt.find(&key).expect("the last one");
    assert!(y > 0.0 && y < 900.0, "the chosen one is in view: {y}");
    page.press(Key::Escape);
    assert!(!palette_is_open(&page.rt.state));
    assert_eq!(page.rt.state.focused_key.as_deref(), Some("page-surface"));
}

#[test]
fn tasks_are_asked_for_only_while_somebody_looks() {
    let asked = |page: &Page| {
        take_commands(&page.log)
            .iter()
            .filter(|command| matches!(command, EngineCommand::GetProcesses { .. }))
            .count()
    };
    let mut page = Page::new(|s| crate::parts::tools::scene_page(s, 77));
    assert_eq!(asked(&page), 0);
    page.act("tasks.open");
    assert!(asked(&page) >= 1);
    page.act("history.open");
    take_commands(&page.log);
    page.t += 10.0;
    page.run();
    assert_eq!(asked(&page), 0);
}

#[test]
fn a_task_can_be_ended_but_not_the_browser() {
    let mut page = Page::new(tasks::scene);
    assert!(page.label("task-11").contains("Web browser"));
    assert!(page.rt.find("task-10-end").is_none());
    page.rt.click("task-11-end");
    page.run();
    assert!(
        take_commands(&page.log)
            .iter()
            .any(|command| matches!(command, EngineCommand::EndProcess { pid: 11, .. }))
    );
}

#[test]
fn diagnostics_report_gpu_and_cpu_fallback() {
    let mut page = Page::new(|s| {
        s.gpu.enabled = true;
        s.gpu.configured = true;
        s.gpu.render_node = Some((226, 128));
        s.gpu.modifiers = vec![0];
        s.navigate_active("solene://diagnostics");
    });
    assert!(page.rt.find("diagnostics-page").is_some());
    assert!(page.label("diagnostics-render-node").contains("226:128"));
    assert!(page.label("diagnostics-viewport").contains("1.00x"));
    page.rt.update(|s, _| {
        s.gpu.fallback_views.insert(ViewId::new(7));
    });
    page.run();
    assert_eq!(page.label("diagnostics-mode"), "CPU fallback for views");
    assert!(page.label("diagnostics-fallbacks").contains("view 7"));
}

#[test]
fn the_mode_names_missing_gpu_support() {
    let mut gpu = GpuDiagnostics::default();
    assert_eq!(
        diagnostics::mode(&gpu, false),
        "CPU presentation (engine has no dma-buf frames)"
    );
    assert_eq!(diagnostics::mode(&gpu, true), "CPU presentation");
    gpu.enabled = true;
    assert_eq!(
        diagnostics::mode(&gpu, true),
        "GPU presentation (dma-buf frames)"
    );
    gpu.fallback_views.insert(ViewId::new(7));
    assert_eq!(diagnostics::mode(&gpu, false), "CPU fallback for views");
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
                    ["palette", "task", "diagnostics"]
                        .iter()
                        .any(|part| key.starts_with(part))
                })
            })
            .collect();
        assert!(issues.is_empty(), "{name}: {issues:#?}");
    }
}
