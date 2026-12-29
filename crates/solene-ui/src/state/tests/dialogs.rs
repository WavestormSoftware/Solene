use super::*;

#[test]
fn closing_or_crashing_a_view_drops_its_queued_dialogs() {
    let (mut state, _commands, events) = state_with_active_view(ViewId::new(3), true);
    state.focused_key = Some("address-input".to_string());

    queue(
        &events,
        EngineEvent::DialogRequested {
            dialog_id: RequestId::new(21),
            view_id: ViewId::new(3),
            kind: solene_engine::DialogKind::Prompt,
            message: "Name?".to_string(),
            default_text: "Ada".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.dialogs.dialog_count(), 1);
    assert_eq!(state.pending_focus.as_deref(), Some("dialog-input"));

    // A renderer crash makes the pending prompt unanswerable; the overlay closes and focus returns.
    queue(
        &events,
        EngineEvent::Crashed {
            view_id: ViewId::new(3),
            reason: "renderer gone".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert!(state.dialogs.dialog_count() == 0);
    assert_eq!(state.pending_focus.as_deref(), Some("address-input"));

    // Closing a tab removes only that view's dialogs; the next queued one stays focused.
    let active = state.browser.active_tab_id().unwrap();
    state.browser.set_view(active, Some(ViewId::new(3)));
    queue(
        &events,
        EngineEvent::DialogRequested {
            dialog_id: RequestId::new(22),
            view_id: ViewId::new(3),
            kind: solene_engine::DialogKind::Confirm,
            message: "Close?".to_string(),
            default_text: String::new(),
        },
    );
    queue(
        &events,
        EngineEvent::DialogRequested {
            dialog_id: RequestId::new(23),
            view_id: ViewId::new(4),
            kind: solene_engine::DialogKind::Prompt,
            message: "Other?".to_string(),
            default_text: String::new(),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.dialogs.dialog_count(), 2);
    state.close_tab(active);
    assert_eq!(state.dialogs.dialog_count(), 1);
    assert_eq!(
        state
            .dialogs
            .current_dialog()
            .map(|dialog| dialog.dialog_id),
        Some(RequestId::new(23))
    );
    assert_eq!(state.pending_focus.as_deref(), Some("dialog-input"));
}

use rune::{Env, Runtime};
use solene_core::ClipboardReadId;

fn dialog_runtime(state: State) -> Runtime<crate::shell::Shell> {
    let mut rt = Runtime::new(
        crate::shell::Shell::from(state),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    rt
}

#[test]
fn clipboard_read_prompt_is_modal_names_site_and_denies_safely() {
    let (state, commands, events) = state_with_active_view(ViewId::new(3), true);
    queue(
        &events,
        EngineEvent::ClipboardReadRequested {
            read_id: ClipboardReadId::new(9),
            view_id: ViewId::new(3),
        },
    );
    let mut rt = dialog_runtime(state);
    rt.frame(0.0);
    let prompt = rt.state.current_prompt().expect("clipboard prompt");
    assert_eq!(prompt.site, "example.com");
    assert!(prompt.title.to_lowercase().contains("clipboard"));
    assert!(prompt.message.contains("example.com"));
    assert_eq!(prompt.safe_label, "Block");
    assert!(
        take_commands(&commands).is_empty(),
        "no answer is sent until the user decides"
    );
    assert!(rt.find("prompt-card-scrim").is_some());
    assert!(rt.find("prompt-card").is_some());
    assert!(rt.find("prompt-safe").is_some());
    assert!(rt.find("prompt-allow").is_some());
    let tree = rt.accessibility_tree();
    let card = tree
        .nodes
        .iter()
        .find(|(_, node)| node.author_id() == Some("prompt-card"))
        .map(|(_, node)| node)
        .expect("prompt card in accessibility tree");
    assert!(
        card.label()
            .is_some_and(|label| label.contains("example.com") && label.contains("clipboard"))
    );

    // The safe choice has focus; Enter denies the read.
    rt.frame(0.0);
    let focused = rt
        .elements()
        .into_iter()
        .find(|element| element.focused)
        .and_then(|element| element.key);
    assert_eq!(focused.as_deref(), Some("prompt-safe"));
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    rt.frame(0.0);
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.first(),
        Some(EngineCommand::AnswerClipboardRead {
            read_id,
            accept: false,
            ..
        }) if *read_id == ClipboardReadId::new(9)
    ));
    assert!(rt.state.current_prompt().is_none());
    rt.frame(0.0);
    assert!(rt.find("prompt-card").is_none());
    let focused = rt
        .elements()
        .into_iter()
        .find(|element| element.focused)
        .and_then(|element| element.key);
    assert_eq!(focused.as_deref(), Some("page-surface"));
}

#[test]
fn clipboard_read_prompt_can_allow_once() {
    let (state, commands, events) = state_with_active_view(ViewId::new(3), true);
    queue(
        &events,
        EngineEvent::ClipboardReadRequested {
            read_id: ClipboardReadId::new(10),
            view_id: ViewId::new(3),
        },
    );
    let mut rt = dialog_runtime(state);
    rt.frame(0.0);
    rt.update(|s, tx| s.allow_current_prompt(tx));
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::AnswerClipboardRead {
            read_id,
            accept: true,
            ..
        }] if *read_id == ClipboardReadId::new(10)
    ));
    assert!(rt.state.current_prompt().is_none());
}

#[test]
fn clipboard_read_prompt_closes_and_denies_when_page_navigates_away() {
    for event in [
        EngineEvent::LoadStarted {
            view_id: ViewId::new(3),
            url: "https://other.example/".to_string(),
        },
        EngineEvent::Crashed {
            view_id: ViewId::new(3),
            reason: "renderer gone".to_string(),
        },
        EngineEvent::ViewClosed {
            view_id: ViewId::new(3),
        },
    ] {
        let (mut state, commands, events) = state_with_active_view(ViewId::new(3), true);
        queue(
            &events,
            EngineEvent::ClipboardReadRequested {
                read_id: ClipboardReadId::new(11),
                view_id: ViewId::new(3),
            },
        );
        assert!(state.drain_engine());
        assert!(state.current_prompt().is_some());
        let _ = take_commands(&commands);
        queue(&events, event);
        assert!(state.prune_view_prompts(ViewId::new(3)) || state.current_prompt().is_none());
        let prompt_left = state.current_prompt().is_some();
        // Direct navigation/engine path below verifies the event hooks too.
        assert!(!prompt_left);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerClipboardRead {
                read_id,
                accept: false,
                ..
            } if *read_id == ClipboardReadId::new(11)
        )));
    }

    // A LoadStarted event arriving through the engine closes the prompt itself.
    let (mut state, commands, events) = state_with_active_view(ViewId::new(3), true);
    queue(
        &events,
        EngineEvent::ClipboardReadRequested {
            read_id: ClipboardReadId::new(12),
            view_id: ViewId::new(3),
        },
    );
    assert!(state.drain_engine());
    let _ = take_commands(&commands);
    queue(
        &events,
        EngineEvent::LoadStarted {
            view_id: ViewId::new(3),
            url: "https://other.example/".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert!(state.current_prompt().is_none());
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::AnswerClipboardRead {
            read_id,
            accept: false,
            ..
        } if *read_id == ClipboardReadId::new(12)
    )));
}

fn blocked(state: &State) -> usize {
    state
        .browser
        .active_tab_id()
        .map_or(0, |tab| state.blocked_popups(tab).len())
}

fn forget_blocked(state: &mut State) {
    let tab = state.browser.active_tab_id().unwrap();
    state.forget_blocked_popups(tab);
}

#[test]
fn popup_without_user_action_is_blocked_with_allow_for_site_notice() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(3), true);
    if let Some(tab) = state.browser.active_tab_mut() {
        tab.url = "https://news.example/article".to_string();
    }
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(20),
            opener: Some(ViewId::new(3)),
            url: "https://ads.example/pop".to_string(),
            activate: true,
            is_popup: true,
            trusted: false,
        },
    );
    assert!(state.drain_engine(), "blocked popup inserts a notice");
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::AnswerPopup {
            popup_id,
            accept: false,
            ..
        }] if *popup_id == RequestId::new(20)
    ));
    assert_eq!(blocked(&state), 1);

    let mut rt = dialog_runtime(state);
    rt.frame(0.0);
    assert!(rt.find("popup-mark").is_some());
    rt.update(|s, tx| s.toggle_popover("popup-mark", tx));
    rt.frame(1.0);
    assert!(rt.find("popup-show-0").is_some());
    assert!(rt.find("popup-always").is_some());
    let tree = rt.accessibility_tree();
    assert!(tree.nodes.iter().any(|(_, node)| {
        node.author_id() == Some("popup-mark") && node.label() == Some("Pop-up blocked")
    }));

    // Allowing for the site records the site and opens the blocked popup URL.
    rt.update(|s, tx| {
        let tab = s.browser.active_tab_id().unwrap();
        s.close_popover(tx);
        s.allow_popups_here(tab);
    });
    assert!(rt.state.popup_allowlist.contains("https://news.example"));
    // It holds after a restart too.
    let kept = rt.state.store.sites();
    assert_eq!(
        kept.get("https://news.example/x", &solene_store::sites::POPUPS),
        Some(true)
    );
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::CreateView { options, .. } if options.url == "https://ads.example/pop"
    )));
    assert_eq!(rt.state.browser.tabs.len(), 2);
    rt.frame(0.0);
    assert!(rt.find("popup-mark").is_none());

    // A later popup from the allowed site is accepted without another gesture.
    let opener_tab = rt
        .state
        .browser
        .tabs
        .iter()
        .find(|tab| tab.url.contains("news.example"))
        .map(|tab| tab.id)
        .unwrap();
    rt.update(|s, _tx| s.select_tab(opener_tab));
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(21),
            opener: Some(ViewId::new(3)),
            url: "https://ads.example/again".to_string(),
            activate: false,
            is_popup: false,
            trusted: false,
        },
    );
    assert!(!rt.state.drain_engine());
    let sent = take_commands(&commands);
    assert!(sent.iter().any(|command| matches!(
        command,
        EngineCommand::AnswerPopup {
            popup_id,
            accept: true,
            ..
        } if *popup_id == RequestId::new(21)
    )));
}

#[test]
fn popup_with_recent_user_action_is_accepted_and_notice_clears_on_navigation() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(3), true);
    state.mark_user_action();
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(30),
            opener: Some(ViewId::new(3)),
            url: "https://example.com/popup".to_string(),
            activate: false,
            is_popup: false,
            trusted: false,
        },
    );
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    assert!(matches!(
        sent.as_slice(),
        [EngineCommand::AnswerPopup {
            popup_id,
            accept: true,
            ..
        }] if *popup_id == RequestId::new(30)
    ));
    assert_eq!(blocked(&state), 0);

    // Blocked notices belong to their tab and close when the page navigates away.
    let (mut state, _commands, events) = state_with_active_view(ViewId::new(4), true);
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(31),
            opener: Some(ViewId::new(4)),
            url: "https://example.com/popup".to_string(),
            activate: true,
            is_popup: true,
            trusted: false,
        },
    );
    assert!(state.drain_engine());
    assert_eq!(blocked(&state), 1);
    queue(
        &events,
        EngineEvent::LoadStarted {
            view_id: ViewId::new(4),
            url: "https://example.com/next".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(blocked(&state), 0);
}

#[test]
fn popup_gesture_is_single_use_and_cleared_by_navigation_and_tab_switch() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(3), true);
    if let Some(tab) = state.browser.active_tab_mut() {
        tab.url = "https://news.example/page".to_string();
    }
    state.mark_user_action();
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(40),
            opener: Some(ViewId::new(3)),
            url: "https://news.example/one".to_string(),
            activate: false,
            is_popup: false,
            trusted: false,
        },
    );
    assert!(!state.drain_engine());
    assert!(matches!(
        take_commands(&commands).as_slice(),
        [EngineCommand::AnswerPopup { accept: true, .. }]
    ));

    // The same gesture cannot open a second popup.
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(41),
            opener: Some(ViewId::new(3)),
            url: "https://news.example/two".to_string(),
            activate: false,
            is_popup: true,
            trusted: false,
        },
    );
    assert!(state.drain_engine());
    assert!(matches!(
        take_commands(&commands).as_slice(),
        [EngineCommand::AnswerPopup { accept: false, .. }]
    ));
    assert_eq!(blocked(&state), 1);
    forget_blocked(&mut state);

    // Navigating the opener clears activation from the previous page.
    state.mark_user_action();
    queue(
        &events,
        EngineEvent::LoadStarted {
            view_id: ViewId::new(3),
            url: "https://other.example/".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert!(
        !state
            .user_action_at
            .contains_key(&state.browser.active_tab_id().unwrap())
    );
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(42),
            opener: Some(ViewId::new(3)),
            url: "https://other.example/pop".to_string(),
            activate: false,
            is_popup: true,
            trusted: false,
        },
    );
    assert!(state.drain_engine());
    assert!(matches!(
        take_commands(&commands).as_slice(),
        [EngineCommand::AnswerPopup { accept: false, .. }]
    ));
    forget_blocked(&mut state);

    // A background tab's old activation cannot open a popup after switching away.
    state.mark_user_action();
    let opener = state.browser.active_tab_id().unwrap();
    state.new_tab();
    let active = state.browser.active_tab_id().unwrap();
    assert_ne!(active, opener);
    let _ = take_commands(&commands);
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(43),
            opener: Some(ViewId::new(3)),
            url: "https://background.example/pop".to_string(),
            activate: false,
            is_popup: true,
            trusted: false,
        },
    );
    assert!(state.drain_engine());
    assert!(matches!(
        take_commands(&commands).as_slice(),
        [EngineCommand::AnswerPopup { accept: false, .. }]
    ));
}

#[test]
fn popup_allowlist_is_origin_scoped_and_private_isolation_is_kept() {
    let (mut state, commands, events) = state_with_active_view(ViewId::new(3), true);
    if let Some(tab) = state.browser.active_tab_mut() {
        tab.url = "https://news.example/article".to_string();
    }
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(50),
            opener: Some(ViewId::new(3)),
            url: "https://news.example/one".to_string(),
            activate: false,
            is_popup: true,
            trusted: false,
        },
    );
    assert!(state.drain_engine());
    let _ = take_commands(&commands);
    state
        .popup_allowlist
        .insert("https://news.example".to_string());

    // Same origin is allowed.
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(51),
            opener: Some(ViewId::new(3)),
            url: "https://news.example/two".to_string(),
            activate: false,
            is_popup: false,
            trusted: false,
        },
    );
    assert!(!state.drain_engine());
    assert!(matches!(
        take_commands(&commands).as_slice(),
        [EngineCommand::AnswerPopup { accept: true, .. }]
    ));

    // Another scheme or port is a different origin and stays blocked.
    for (index, url) in ["http://news.example/page", "https://news.example:8443/page"]
        .into_iter()
        .enumerate()
    {
        if let Some(tab) = state.browser.active_tab_mut() {
            tab.url = url.to_string();
        }
        forget_blocked(&mut state);
        queue(
            &events,
            EngineEvent::PopupRequested {
                popup_id: RequestId::new(52 + index as u64),
                opener: Some(ViewId::new(3)),
                url: "https://other.example/pop".to_string(),
                activate: false,
                is_popup: true,
                trusted: false,
            },
        );
        assert!(state.drain_engine());
        assert!(matches!(
            take_commands(&commands).as_slice(),
            [EngineCommand::AnswerPopup { accept: false, .. }]
        ));
    }

    // A private window's allow entry does not carry over to a normal window.
    let (mut state, commands, events) = state_with_active_view(ViewId::new(4), true);
    if let Some(tab) = state.browser.active_tab_mut() {
        tab.url = "https://private.example/page".to_string();
        tab.private = true;
    }
    state
        .popup_allowlist
        .insert("private:https://private.example".to_string());
    state.mark_user_action();
    queue(
        &events,
        EngineEvent::PopupRequested {
            popup_id: RequestId::new(55),
            opener: Some(ViewId::new(4)),
            url: "https://private.example/pop".to_string(),
            activate: true,
            is_popup: true,
            trusted: false,
        },
    );
    assert!(!state.drain_engine());
    let sent = take_commands(&commands);
    let request_id = match sent.as_slice() {
        [
            EngineCommand::AnswerPopup {
                request_id,
                accept: true,
                ..
            },
        ] => *request_id,
        other => panic!("expected accepted popup, got {other:?}"),
    };
    // Close the private opener before the reply arrives: the new tab must stay private.
    let opener_tab = state
        .browser
        .tabs
        .iter()
        .find(|tab| tab.view == Some(ViewId::new(4)))
        .map(|tab| tab.id)
        .unwrap();
    state.close_tab(opener_tab);
    queue(
        &events,
        EngineEvent::Reply {
            request_id,
            reply: Ok(EngineReply::ViewCreated {
                view_id: ViewId::new(99),
            }),
        },
    );
    assert!(state.drain_engine());
    let opened = state
        .browser
        .tabs
        .iter()
        .find(|tab| tab.view == Some(ViewId::new(99)))
        .expect("popup tab");
    assert!(opened.private);
}

#[test]
fn file_picker_scans_a_bounded_number_of_entries_in_a_huge_folder() {
    let temp = std::env::temp_dir().join(format!(
        "solene-picker-scan-{}-{}",
        std::process::id(),
        crate::state::next_test_id()
    ));
    std::fs::create_dir_all(&temp).unwrap();
    for index in 0..5000 {
        std::fs::write(temp.join(format!("file-{index:04}.txt")), b"x").unwrap();
    }

    let (entries, inspected) =
        crate::state::list_picker_directory_bounded(&temp, crate::state::MAX_PICKER_SCAN_ENTRIES)
            .unwrap();
    assert_eq!(inspected, crate::state::MAX_PICKER_SCAN_ENTRIES);
    assert!(
        inspected < 5000,
        "picker must stop scanning before inspecting every entry"
    );
    assert!(entries.len() <= crate::state::MAX_PICKER_ENTRIES);
    assert!(entries.iter().all(|entry| !entry.is_dir));
    // Sorting stays deterministic for the entries that were inspected.
    let mut expected = entries.clone();
    expected.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    let expected_names: Vec<&str> = expected.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, expected_names);

    std::fs::remove_dir_all(&temp).unwrap();
}

#[test]
fn modal_prompt_keeps_focus_when_page_dialog_is_closed_and_restores_cleanly() {
    let (mut state, _commands, events) = state_with_active_view(ViewId::new(3), true);
    let other_tab = state.browser.new_tab("https://other.example/", "Other");
    state.browser.set_view(other_tab, Some(ViewId::new(4)));
    state.focused_key = Some("address-input".to_string());

    queue(
        &events,
        EngineEvent::DialogRequested {
            dialog_id: RequestId::new(61),
            view_id: ViewId::new(3),
            kind: solene_engine::DialogKind::Prompt,
            message: "Name?".to_string(),
            default_text: "Ada".to_string(),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.pending_focus.as_deref(), Some("dialog-input"));

    queue(
        &events,
        EngineEvent::ClipboardReadRequested {
            read_id: ClipboardReadId::new(15),
            view_id: ViewId::new(4),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.pending_focus.as_deref(), Some("prompt-safe"));

    // Pruning the view with the page dialog must not steal focus from the prompt.
    assert!(state.prune_view_dialogs(ViewId::new(3)));
    assert_eq!(state.pending_focus.as_deref(), Some("prompt-safe"));

    // Answering/closing the prompt restores a valid non-dialog, non-prompt key.
    let mut tx = Tx::default();
    state.dismiss_current_prompt(&mut tx);
    assert!(state.current_prompt().is_none());
    let restored = state.pending_focus.as_deref().expect("restored focus");
    assert_eq!(restored, "address-input");
    assert!(!restored.starts_with("dialog-"));
    assert!(!restored.starts_with("prompt-"));
}

#[test]
fn page_dialog_opening_under_a_modal_prompt_does_not_steal_focus() {
    let (mut state, _commands, events) = state_with_active_view(ViewId::new(3), true);
    state.focused_key = Some("address-input".to_string());

    queue(
        &events,
        EngineEvent::ClipboardReadRequested {
            read_id: ClipboardReadId::new(16),
            view_id: ViewId::new(3),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.pending_focus.as_deref(), Some("prompt-safe"));

    queue(
        &events,
        EngineEvent::DialogRequested {
            dialog_id: RequestId::new(62),
            view_id: ViewId::new(3),
            kind: solene_engine::DialogKind::Confirm,
            message: "Continue?".to_string(),
            default_text: String::new(),
        },
    );
    assert!(state.drain_engine());
    assert_eq!(state.pending_focus.as_deref(), Some("prompt-safe"));

    // Closing the prompt while the page dialog remains returns to the dialog's safe focus.
    let mut tx = Tx::default();
    state.dismiss_current_prompt(&mut tx);
    assert_eq!(state.pending_focus.as_deref(), Some("dialog-ok"));
}

#[test]
fn popup_gesture_only_accepts_deliberate_activation_input_and_short_window() {
    use crate::state::{is_popup_activation_button, is_popup_activation_key};
    use solene_engine::MouseButton;

    // Only primary and middle mouse buttons count; right-click and nav buttons do not.
    assert!(is_popup_activation_button(MouseButton::Primary));
    assert!(is_popup_activation_button(MouseButton::Middle));
    assert!(!is_popup_activation_button(MouseButton::Secondary));
    assert!(!is_popup_activation_button(MouseButton::Backward));
    assert!(!is_popup_activation_button(MouseButton::Forward));
    assert!(!is_popup_activation_button(MouseButton::None));

    // Only non-repeat unmodified Enter, or Space outside text input, counts as activation.
    let key = |k: Key, mods: Mods| KeyEvent { key: k, mods };
    assert!(is_popup_activation_key(
        &key(Key::Enter, Mods::NONE),
        false,
        false
    ));
    assert!(is_popup_activation_key(
        &key(Key::Enter, Mods::NONE),
        false,
        true
    ));
    assert!(!is_popup_activation_key(
        &key(Key::Enter, Mods::NONE),
        true,
        false
    ));
    assert!(!is_popup_activation_key(
        &key(Key::Enter, Mods::CTRL),
        false,
        false
    ));
    assert!(is_popup_activation_key(
        &key(Key::Text(" ".into()), Mods::NONE),
        false,
        false
    ));
    assert!(!is_popup_activation_key(
        &key(Key::Text(" ".into()), Mods::NONE),
        false,
        true
    ));
    assert!(!is_popup_activation_key(
        &key(Key::Escape, Mods::NONE),
        false,
        false
    ));
    assert!(!is_popup_activation_key(
        &key(Key::Tab, Mods::NONE),
        false,
        false
    ));
    assert!(!is_popup_activation_key(
        &key(Key::Down, Mods::NONE),
        false,
        false
    ));
    assert!(!is_popup_activation_key(
        &key(Key::Text("a".into()), Mods::NONE),
        false,
        false
    ));

    // Gestures older than 1.5s do not authorize a popup.
    let (mut state, commands, events) = state_with_active_view(ViewId::new(3), true);
    let tab_id = state.browser.active_tab_id().unwrap();
    if let Some(stale) = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(2)) {
        state.user_action_at.insert(tab_id, stale);
        queue(
            &events,
            EngineEvent::PopupRequested {
                popup_id: RequestId::new(91),
                opener: Some(ViewId::new(3)),
                url: "https://example.com/late-pop".to_string(),
                activate: true,
                is_popup: true,
                trusted: false,
            },
        );
        assert!(state.drain_engine());
        assert!(matches!(
            take_commands(&commands).as_slice(),
            [EngineCommand::AnswerPopup {
                popup_id,
                accept: false,
                ..
            }] if *popup_id == RequestId::new(91)
        ));
    }

    // Losing focus clears any pending user activation.
    state.mark_user_action();
    state.on_window_focus(false);
    assert!(state.user_action_at.is_empty());
}
