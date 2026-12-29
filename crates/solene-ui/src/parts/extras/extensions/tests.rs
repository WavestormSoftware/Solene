//! The manager and its questions.

use super::*;
use crate::shell::Shell;
use rune::{Env, Key, KeyEvent, Mods, Runtime};
use solene_core::{AppearanceMode, LoadState};
use solene_engine::{
    Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub(super) type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
pub(super) type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

struct FakeEngine {
    commands: CommandLog,
    events: EventQueue,
}

impl FakeEngine {
    fn new() -> (Self, CommandLog, EventQueue) {
        let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
        let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
        (
            Self {
                commands: Arc::clone(&commands),
                events: Arc::clone(&events),
            },
            commands,
            events,
        )
    }
}

impl Engine for FakeEngine {
    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            cpu_frames: true,
            dmabuf_frames: false,
            popups: true,
            crash_events: true,
        }
    }

    fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
        self.commands.lock().unwrap().push(command);
        Ok(())
    }

    fn poll_event(&self) -> Option<EngineEvent> {
        self.events.lock().unwrap().pop_front()
    }

    fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

    fn shutdown(&self) -> Result<(), EngineError> {
        Ok(())
    }
}

pub(super) fn fake_state() -> (State, CommandLog, EventQueue) {
    let (engine, commands, events) = FakeEngine::new();
    (State::for_test(Box::new(engine)), commands, events)
}

pub(super) fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
    std::mem::take(&mut *commands.lock().unwrap())
}

fn runtime(state: State) -> Runtime<Shell> {
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    rt.on_key = Some(crate::shell::key);
    rt
}

fn sample_state_json() -> String {
    r#"{
        "allow_unsigned": false,
        "active_view": 5,
        "extensions": [
            {
                "id": "sample@example",
                "name": "Sample Extension",
                "version": "1.2.3",
                "enabled": true,
                "loaded": true,
                "blocked": false,
                "load_error": null,
                "pinned": true,
                "has_options": true,
                "has_sidebar": true,
                "opens_sidebar": false,
                "private_allowed": false,
                "private_refused": false,
                "is_update_pending": false,
                "permissions": [{"heading": "Permissions", "lines": ["Read pages", "Block requests"]}],
                "action": {
                    "title": "Sample",
                    "badge_text": "7",
                    "badge_background_color": [10, 20, 30, 255],
                    "badge_text_color": [240, 240, 240, 255],
                    "enabled": true,
                    "opens_sidebar": false,
                    "has_popup": true,
                    "has_icon": true
                }
            },
            {
                "id": "blocked@example",
                "name": "Blocked One",
                "version": "0.1",
                "enabled": false,
                "loaded": false,
                "blocked": true,
                "load_error": "Manifest V3 background service workers are not supported.",
                "pinned": false,
                "has_options": false,
                "private_allowed": false,
                "private_refused": true,
                "is_update_pending": false,
                "permissions": []
            }
        ],
        "toolbar": [
            {
                "extension_id": "sample@example",
                "name": "Sample Extension",
                "title": "Sample",
                "badge_text": "7",
                "badge_background_color": [10, 20, 30, 255],
                "badge_text_color": [240, 240, 240, 255],
                "enabled": true,
                "opens_sidebar": false,
                "has_popup": true,
                "has_icon": true,
                "pinned": true
            }
        ],
        "shortcuts": [],
        "sidebars": [],
        "sidebar": null,
        "popup": null
    }"#
    .to_string()
}

fn manager_state(with_view: bool) -> (State, CommandLog) {
    let (mut state, commands, _events) = fake_state();
    let tab = state.browser.active_tab_id().unwrap();
    if let Some(tab) = state.browser.tab_mut(tab) {
        tab.url = "solene://extensions".to_string();
        tab.title = "Extensions".to_string();
        tab.navigation.load = LoadState::Loaded;
    }
    if with_view {
        state
            .browser
            .set_view(tab, Some(solene_core::ViewId::new(5)));
    }
    assert!(state.apply_extensions_state_json(&sample_state_json()));
    state.extensions.started = false;
    let _ = take_commands(&commands);
    (state, commands)
}

fn focus_key(rt: &mut Runtime<Shell>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|element| element.focused)
        .and_then(|element| element.key)
}

#[test]
fn manager_page_renders_all_sections_in_all_themes() {
    for (theme, mode) in [
        ("neutral", AppearanceMode::Light),
        ("neutral", AppearanceMode::Dark),
        ("wavestorm", AppearanceMode::Dark),
    ] {
        let (mut state, _commands) = manager_state(false);
        state.config.appearance.theme = theme.to_string();
        state.config.appearance.mode = mode;
        state.parts.extras.extensions.open = Some("sample@example".into());
        let mut rt = runtime(state);
        rt.frame(0.0);
        for key in [
            "extensions-page",
            "extensions-heading",
            "extensions-refresh",
            "extensions-limits",
            "extensions-install-submit",
            "ext-allow-unsigned",
            "extensions-list",
            "extensions-card-0",
            "extensions-card-1",
            "extensions-badge-0",
            "extensions-pin-0",
            "extensions-enable-0",
            "extensions-remove-0",
            "extensions-private-0",
            "extensions-permissions-0",
            "extensions-options-0",
            "extensions-status-0",
            "extensions-load-error-1",
        ] {
            assert!(
                rt.find(key).is_some(),
                "theme {theme}/{mode:?} missing {key}"
            );
        }
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("extensions-heading") && node.label() == Some("Extensions")
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("ext-allow-unsigned")
                && node.label() == Some("Allow unsigned extensions")
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("extensions-card-0")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Sample Extension"))
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("Block requests"))
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("background service worker"))
        }));
        let issues: Vec<_> =
            rt.a11y_audit_with(&rune::A11yAuditOptions::all())
                .into_iter()
                // The check mixes see-through colours in linear light, the
                // screen does not. The theme tests cover text on a group.
                .filter(|issue| issue.rule != rune::A11yAuditRule::LowTextContrast)
                .filter(|issue| {
                    issue.key.as_deref().is_some_and(|key| {
                        key.starts_with("extensions-") || key.starts_with("ext-")
                    })
                })
                .collect();
        assert!(issues.is_empty(), "theme {theme}/{mode:?}: {issues:#?}");
    }
}

#[test]
fn manager_controls_validate_install_and_send_commands() {
    let (state, commands) = manager_state(true);
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 3600.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    rt.on_key = Some(crate::shell::key);
    rt.frame(0.0);
    let _ = take_commands(&commands);

    // A path that is no file shows an inline error and sends nothing.
    let choose = |rt: &mut Runtime<Shell>, path: &str| {
        rt.click("extensions-install-submit");
        rt.frame(0.0);
        rt.resolve_file_dialog(Some(path.into())).unwrap();
        rt.frame(0.0);
    };
    choose(&mut rt, "relative.xpi");
    assert!(rt.find("extensions-install-error").is_some());
    assert!(
        !take_commands(&commands)
            .iter()
            .any(|command| matches!(command, EngineCommand::ExtensionInstall { .. }))
    );
    choose(&mut rt, "/tmp/sample.xpi");
    assert!(rt.find("extensions-install-status").is_some());
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionInstall { path, .. } if path == "/tmp/sample.xpi"
    )));

    rt.click("ext-allow-unsigned");
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionSetAllowUnsigned { enabled: true, .. }
    )));
    assert!(rt.state.extensions.allow_unsigned);
    assert!(rt.find("extensions-unsigned-warning").is_some());

    rt.click("extensions-more-0");
    rt.frame(0.0);
    rt.click("extensions-pin-0");
    rt.frame(0.0);
    rt.click("extensions-enable-0");
    rt.frame(0.0);
    rt.click("extensions-private-0");
    rt.frame(0.0);
    rt.click("extensions-options-0");
    rt.frame(0.0);
    rt.click("extensions-remove-0");
    rt.frame(0.0);
    rt.click("ext-remove-accept");
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionSetPinned { extension_id, pinned: false, .. }
            if extension_id == "sample@example"
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionSetEnabled { extension_id, enabled: false, .. }
            if extension_id == "sample@example"
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionSetPrivateAllowed { extension_id, allowed: true, .. }
            if extension_id == "sample@example"
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionOpenOptions { extension_id, view_id, .. }
            if extension_id == "sample@example"
                && *view_id == solene_core::ViewId::new(5)
    )));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionRemove { extension_id, .. }
            if extension_id == "sample@example"
    )));

    // Refresh sends ExtensionsList.
    let _ = take_commands(&commands);
    rt.click("extensions-refresh");
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(
        sent.iter()
            .any(|command| matches!(command, EngineCommand::ExtensionsList { .. }))
    );
}

#[test]
fn install_modal_focuses_cancel_warns_unsigned_and_answers() {
    let (mut state, commands, _events) = fake_state();
    let install_json = r#"{
        "is_update": false,
        "title": "Example Extension",
        "version_line": "1.0.0",
        "intro": "This extension can read all pages.",
        "groups": [{"heading": "Permissions", "lines": ["Read all pages"]}],
        "kept_groups": [],
        "notice": "",
        "is_signed": false,
        "is_reapproval": false,
        "replaces_folder_copy": false
    }"#;
    assert!(state.on_extension_install_prompt(9, install_json.to_string()));
    let mut rt = runtime(state);
    rt.frame(0.0);
    rt.frame(0.0);
    for key in [
        "ext-install-scrim",
        "ext-install",
        "ext-install-unsigned-warning",
        "ext-install-cancel",
        "ext-install-accept",
    ] {
        assert!(rt.find(key).is_some(), "missing {key}");
    }
    assert_eq!(focus_key(&mut rt).as_deref(), Some("ext-install-cancel"));
    let tree = rt.accessibility_tree();
    let card = tree
        .nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some("ext-install"))
        .map(|(_, node)| node)
        .expect("install card in a11y tree");
    assert_eq!(format!("{:?}", card.role()), "AlertDialog");
    assert!(
        card.label()
            .is_some_and(|label| label.contains("Example Extension"))
    );
    let _ = take_commands(&commands);

    rt.click("ext-install-accept");
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::AnswerExtensionInstall {
            prompt_id: 9,
            accept: true,
            ..
        }
    )));
    assert!(rt.state.extensions.install_prompt.is_none());
    assert!(rt.find("ext-install").is_none());

    // Escape cancels the prompt safely.
    assert!(
        rt.state
            .on_extension_install_prompt(10, install_json.to_string())
    );
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(focus_key(&mut rt).as_deref(), Some("ext-install-cancel"));
    let _ = take_commands(&commands);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::NONE,
    });
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::AnswerExtensionInstall {
            prompt_id: 10,
            accept: false,
            ..
        }
    )));
    assert!(rt.state.extensions.install_prompt.is_none());
}

#[test]
fn permission_modal_denies_safely_and_answers_allow() {
    let (mut state, commands, _events) = fake_state();
    let permission_json = r#"{
        "title": "Sample wants new permissions",
        "intro": "These permissions are needed.",
        "groups": [{"heading": "New", "lines": ["Read all pages"]}]
    }"#;
    assert!(state.on_extension_permission_prompt(20, permission_json.to_string()));
    let mut rt = runtime(state);
    rt.frame(0.0);
    rt.frame(0.0);
    for key in [
        "ext-perm-scrim",
        "ext-perm",
        "ext-perm-deny",
        "ext-perm-allow",
    ] {
        assert!(rt.find(key).is_some(), "missing {key}");
    }
    assert_eq!(focus_key(&mut rt).as_deref(), Some("ext-perm-deny"));
    let tree = rt.accessibility_tree();
    let card = tree
        .nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some("ext-perm"))
        .map(|(_, node)| node)
        .expect("permission card");
    assert_eq!(format!("{:?}", card.role()), "AlertDialog");
    let _ = take_commands(&commands);

    // Escape denies.
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::NONE,
    });
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::AnswerExtensionPermission {
            prompt_id: 20,
            accept: false,
            ..
        }
    )));
    assert!(rt.state.extensions.permission_prompt.is_none());

    assert!(
        rt.state
            .on_extension_permission_prompt(21, permission_json.to_string())
    );
    rt.frame(0.0);
    rt.frame(0.0);
    let _ = take_commands(&commands);
    rt.click("ext-perm-allow");
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::AnswerExtensionPermission {
            prompt_id: 21,
            accept: true,
            ..
        }
    )));
    assert!(rt.state.extensions.permission_prompt.is_none());
}

#[test]
fn a_word_of_an_extension_is_a_notice_like_any_other() {
    let (mut state, _commands, _events) = fake_state();
    state.on_extension_notice(
        "Update available".to_string(),
        "Sample Extension 1.3 is ready.".to_string(),
    );
    let mut rt = runtime(state);
    rt.frame(0.0);
    let id = rt.state.notices[0].id;
    let key = format!("notice-{id}");
    assert!(rt.find("page-card").is_some());
    assert!(rt.find("toolbar").is_some());
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().any(|(_, node)| {
        node.author_id() == Some(key.as_str())
            && node
                .label()
                .is_some_and(|label| label.contains("Sample Extension 1.3"))
    }));
    rt.click(&format!("{key}-close"));
    rt.frame(0.0);
    assert!(rt.state.notices.is_empty());
}

#[test]
fn toolbar_actions_render_badges_and_send_click_action() {
    let (mut state, commands, _events) = fake_state();
    let tab = state.browser.active_tab_id().unwrap();
    if let Some(tab) = state.browser.tab_mut(tab) {
        tab.url = "https://example.com/".to_string();
        tab.title = "Example Domain".to_string();
        tab.navigation.load = LoadState::Loaded;
    }
    state
        .browser
        .set_view(tab, Some(solene_core::ViewId::new(11)));
    assert!(state.apply_extensions_state_json(&sample_state_json()));
    state.extensions.started = false;
    let _ = take_commands(&commands);
    let mut rt = runtime(state);
    rt.frame(0.0);
    assert!(rt.find("tb-ext-action-0").is_some());
    assert!(rt.find("tb-ext-badge-0").is_some());
    let tree = rt.accessibility_tree();
    let action = tree
        .nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some("tb-ext-action-0"))
        .map(|(_, node)| node)
        .expect("toolbar extension action");
    assert_eq!(format!("{:?}", action.role()), "Button");
    assert!(
        action
            .label()
            .is_some_and(|label| label.contains("Sample") && label.contains("7"))
    );
    rt.click("tb-ext-action-0");
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::ExtensionClickAction { view_id, extension_id, .. }
            if *view_id == solene_core::ViewId::new(11)
                && extension_id == "sample@example"
    )));

    // Without a page the click waits for an empty one.
    let (mut state, commands, _events) = fake_state();
    assert!(state.apply_extensions_state_json(&sample_state_json()));
    state.extensions.started = false;
    let _ = take_commands(&commands);
    let mut rt = runtime(state);
    rt.frame(0.0);
    rt.click("tb-ext-action-0");
    rt.frame(0.0);
    let sent = take_commands(&commands);
    let clicked =
        |command: &EngineCommand| matches!(command, EngineCommand::ExtensionClickAction { .. });
    assert!(!sent.iter().any(clicked));
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::CreateView { options, .. } if options.url == "about:blank"
    )));
}

#[test]
fn extensions_menu_lists_installed_extensions() {
    let (mut state, _commands, _events) = fake_state();
    assert!(state.apply_extensions_state_json(&sample_state_json()));
    state.extensions.started = false;
    state.menu = Some(crate::state::MenuKind::Extensions);
    let mut rt = runtime(state);
    rt.frame(0.0);
    assert!(rt.find("extensions-item-install").is_some());
    assert!(rt.find("extensions-item-manage").is_some());
    assert!(rt.find("extensions-item-ext-0").is_some());
    assert!(rt.find("extensions-item-ext-1").is_some());
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().any(|(_, node)| {
        node.author_id() == Some("extensions-item-ext-0")
            && node
                .label()
                .is_some_and(|label| label.contains("Sample Extension"))
    }));
}
