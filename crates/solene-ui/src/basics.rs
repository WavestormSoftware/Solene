//! Everyday browser basics state: popups, page dialogs, clipboard sync and errors.
//! Owned by the everyday-basics builder; hooks are called from `state.rs`.

use std::collections::{HashMap, VecDeque};

use rune::{ClipboardContent, TextEdit, Tx};
use solene_core::{RequestId, ViewId};
use solene_engine::{DialogKind, EngineCommand, EngineError, EngineReply};

use crate::state::State;

#[derive(Debug, Clone)]
pub(crate) struct PopupRequest {
    pub(crate) opener: Option<ViewId>,
    pub(crate) url: String,
    pub(crate) activate: bool,
    pub(crate) is_popup: bool,
}

pub(crate) struct PageDialog {
    pub(crate) dialog_id: RequestId,
    pub(crate) view_id: ViewId,
    pub(crate) kind: DialogKind,
    pub(crate) message: String,
    pub(crate) input: TextEdit,
}

impl PageDialog {
    fn new(
        dialog_id: RequestId,
        view_id: ViewId,
        kind: DialogKind,
        message: String,
        default_text: String,
    ) -> Self {
        Self {
            dialog_id,
            view_id,
            kind,
            message,
            input: TextEdit::new(default_text),
        }
    }

    pub(crate) fn initial_focus_key(&self) -> &'static str {
        match self.kind {
            DialogKind::Prompt => "dialog-input",
            DialogKind::Alert | DialogKind::Confirm => "dialog-ok",
        }
    }
}

#[derive(Default)]
pub(crate) struct BasicsState {
    /// Accepted popup answers still waiting for their `ViewCreated` reply, keyed by
    /// the `AnswerPopup` command's request ID.
    popups: HashMap<RequestId, PopupRequest>,
    /// Page dialogs (alert/confirm/prompt) waiting to be shown, in arrival order.
    dialogs: VecDeque<PageDialog>,
    /// Clipboard text the page wrote and that the UI still needs to put on the
    /// system clipboard via `Tx::copy`.
    clipboard_writes: VecDeque<String>,
    /// Focused UI key before the first queued dialog opened, restored when the
    /// last dialog closes.
    focus_before_dialog: Option<String>,
    /// Scratch edit target used if an edit event arrives after its dialog was
    /// pruned before the next view rebuild.
    stale_dialog_input: TextEdit,
}

impl BasicsState {
    pub(crate) fn current_dialog(&self) -> Option<&PageDialog> {
        self.dialogs.front()
    }

    #[cfg(test)]
    pub(crate) fn dialog_count(&self) -> usize {
        self.dialogs.len()
    }
}

#[allow(dead_code)]
impl State {
    pub(crate) fn on_load_failed(&mut self, view_id: ViewId, url: String, message: String) -> bool {
        let Some(tab_id) = self.tab_for_view(view_id) else {
            return false;
        };
        if !url.is_empty() {
            self.browser.set_url(tab_id, url);
        }
        if self
            .browser
            .tab(tab_id)
            .is_some_and(|tab| tab.title.is_empty() || tab.title == "New Tab")
        {
            let title = crate::state::fallback_title(
                self.browser
                    .tab(tab_id)
                    .map(|tab| tab.url.as_str())
                    .unwrap_or(""),
            );
            if !title.is_empty() {
                self.browser.set_title(tab_id, title);
            }
        }
        self.browser.fail_load(tab_id, message);
        self.refresh_address_if_idle();
        true
    }

    pub(crate) fn on_crashed(&mut self, view_id: ViewId, reason: String) -> bool {
        let Some(tab_id) = self.tab_for_view(view_id) else {
            return false;
        };
        if self
            .browser
            .tab(tab_id)
            .is_some_and(|tab| tab.title.is_empty() || tab.title == "New Tab")
        {
            let title = crate::state::fallback_title(
                self.browser
                    .tab(tab_id)
                    .map(|tab| tab.url.as_str())
                    .unwrap_or(""),
            );
            if !title.is_empty() {
                self.browser.set_title(tab_id, title);
            }
        }
        self.browser.crash(tab_id, reason)
    }

    pub(crate) fn on_popup_requested(
        &mut self,
        popup_id: RequestId,
        opener: Option<ViewId>,
        url: String,
        activate: bool,
        is_popup: bool,
    ) -> bool {
        // Phase 2 has no popup blocker UI yet: accept every popup request. The tab
        // is created when the engine answers with the popup view's ID.
        let request_id = self.next_request();
        self.basics.popups.insert(
            request_id,
            PopupRequest {
                opener,
                url,
                activate,
                is_popup,
            },
        );
        self.send_untracked(EngineCommand::AnswerPopup {
            request_id,
            popup_id,
            accept: true,
        });
        false
    }

    pub(crate) fn on_clipboard_changed(&mut self, _view_id: ViewId, text: String) -> bool {
        // The page wrote the clipboard (copy/cut or navigator.clipboard.writeText).
        // Echo it to the system clipboard on the next frame's Tx.
        self.basics.clipboard_writes.push_back(text);
        true
    }

    pub(crate) fn on_dialog_requested(
        &mut self,
        dialog_id: RequestId,
        view_id: ViewId,
        kind: DialogKind,
        message: String,
        default_text: String,
    ) -> bool {
        let was_empty = self.basics.dialogs.is_empty();
        let dialog = PageDialog::new(dialog_id, view_id, kind, message, default_text);
        let focus_key = dialog.initial_focus_key();
        self.basics.dialogs.push_back(dialog);
        if was_empty {
            let previous = self
                .focused_key
                .clone()
                .or_else(|| self.address_focused.then(|| "address-input".to_string()));
            self.basics.focus_before_dialog = previous;
            self.pending_focus = Some(focus_key.to_string());
            true
        } else {
            false
        }
    }

    pub(crate) fn handle_basics_reply(
        &mut self,
        request_id: RequestId,
        reply: Result<EngineReply, EngineError>,
    ) -> Option<bool> {
        let popup = self.basics.popups.remove(&request_id)?;
        match reply {
            Ok(EngineReply::ViewCreated { view_id }) => {
                let title = crate::state::fallback_title(&popup.url);
                let title = if title.is_empty() {
                    "New Tab".to_string()
                } else {
                    title
                };
                let tab_id = self.browser.new_tab(popup.url.clone(), title);
                self.browser.begin_navigation(tab_id, popup.url.clone());
                let private = popup
                    .opener
                    .and_then(|opener| self.tab_for_view(opener))
                    .and_then(|tab_id| self.browser.tab(tab_id))
                    .is_some_and(|tab| tab.private);
                if private && let Some(tab) = self.browser.tab_mut(tab_id) {
                    tab.private = true;
                }
                self.browser.set_view(tab_id, Some(view_id));
                self.push_resize_to_tab(tab_id, view_id);
                if popup.activate || popup.is_popup {
                    self.select_tab(tab_id);
                } else {
                    self.sync_view_state();
                }
                self.refresh_address_if_idle();
                Some(true)
            }
            Ok(EngineReply::Empty) | Err(_) => Some(false),
        }
    }

    pub(crate) fn request_page_copy(&mut self) {
        let Some(view_id) = self.browser.active_tab().and_then(|tab| tab.view) else {
            return;
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::CopySelection {
            request_id,
            view_id,
        });
    }

    pub(crate) fn request_page_cut(&mut self) {
        let Some(view_id) = self.browser.active_tab().and_then(|tab| tab.view) else {
            return;
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::CutSelection {
            request_id,
            view_id,
        });
    }

    pub(crate) fn request_page_paste(&mut self, tx: &mut Tx) {
        let Some(view_id) = self.browser.active_tab().and_then(|tab| tab.view) else {
            return;
        };
        tx.read_clipboard(
            move |s: &mut State, content: &ClipboardContent, _tx: &mut Tx| {
                // The clipboard read is asynchronous (for example the X11
                // owner may answer later). Abandon the paste if the tab was
                // switched/hidden or the page lost focus in the meantime.
                if !s.page_can_receive_clipboard_action(view_id) {
                    return;
                }
                let text = content.text().to_string();
                // The engine reads the clipboard from its own copy, so hand it the
                // current system clipboard text before asking it to paste.
                let set_request = s.next_request();
                s.send_untracked(EngineCommand::SetClipboardText {
                    request_id: set_request,
                    text,
                });
                let paste_request = s.next_request();
                s.send_untracked(EngineCommand::PasteFromClipboard {
                    request_id: paste_request,
                    view_id,
                });
            },
        );
    }

    /// Drop queued dialogs that belonged to a view that closed or crashed, so
    /// the overlay never answers with a stale dialog ID. Restores focus if the
    /// visible dialog was among the removed ones.
    pub(crate) fn prune_view_dialogs(&mut self, view_id: ViewId) -> bool {
        if !self
            .basics
            .dialogs
            .iter()
            .any(|dialog| dialog.view_id == view_id)
        {
            return false;
        }
        let front_removed = self
            .basics
            .current_dialog()
            .is_some_and(|dialog| dialog.view_id == view_id);
        self.basics
            .dialogs
            .retain(|dialog| dialog.view_id != view_id);
        if front_removed {
            if let Some(next) = self.basics.current_dialog() {
                self.pending_focus = Some(next.initial_focus_key().to_string());
            } else {
                let previous = self.basics.focus_before_dialog.take();
                self.pending_focus = Some(match previous {
                    Some(key) if !key.is_empty() && !key.starts_with("dialog-") => key,
                    _ => "page-surface".to_string(),
                });
            }
        }
        true
    }

    /// Mirror the system clipboard into the engine so page reads, pastes and
    /// `navigator.clipboard.readText()` see changes made outside Solene.
    pub(crate) fn sync_clipboard_from_system(&mut self, tx: &mut Tx) {
        tx.read_clipboard(
            move |s: &mut State, content: &ClipboardContent, _tx: &mut Tx| {
                let text = content.text().to_string();
                let request_id = s.next_request();
                s.send_untracked(EngineCommand::SetClipboardText { request_id, text });
            },
        );
    }

    pub(crate) fn flush_basics_side_effects(&mut self, tx: &mut Tx) {
        if !self.basics.clipboard_writes.is_empty() {
            let text = self.basics.clipboard_writes.pop_back().unwrap_or_default();
            self.basics.clipboard_writes.clear();
            tx.copy(text);
        }
    }

    pub(crate) fn current_dialog_input_mut(&mut self) -> &mut TextEdit {
        if let Some(dialog) = self.basics.dialogs.front_mut() {
            return &mut dialog.input;
        }
        // The dialog can be pruned by Crashed/ViewClosed before the next view
        // rebuild; an already-queued edit event must not panic.
        self.basics.stale_dialog_input = TextEdit::default();
        &mut self.basics.stale_dialog_input
    }

    pub(crate) fn accept_current_dialog(&mut self, tx: &mut Tx) {
        self.answer_current_dialog(true, tx);
    }

    pub(crate) fn cancel_current_dialog(&mut self, tx: &mut Tx) {
        self.answer_current_dialog(false, tx);
    }

    pub(crate) fn dismiss_current_dialog(&mut self, tx: &mut Tx) {
        let accept = self
            .basics
            .current_dialog()
            .is_some_and(|dialog| dialog.kind == DialogKind::Alert);
        self.answer_current_dialog(accept, tx);
    }

    fn answer_current_dialog(&mut self, accept: bool, tx: &mut Tx) {
        let Some(dialog) = self.basics.dialogs.pop_front() else {
            return;
        };
        let accept = match dialog.kind {
            DialogKind::Alert => true,
            DialogKind::Confirm | DialogKind::Prompt => accept,
        };
        let text = match dialog.kind {
            DialogKind::Prompt if accept => Some(dialog.input.text.clone()),
            DialogKind::Alert | DialogKind::Confirm | DialogKind::Prompt => None,
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerDialog {
            request_id,
            dialog_id: dialog.dialog_id,
            accept,
            text,
        });
        if let Some(next) = self.basics.dialogs.front() {
            self.pending_focus = Some(next.initial_focus_key().to_string());
        } else {
            let previous = self.basics.focus_before_dialog.take();
            match previous {
                Some(key) if !key.is_empty() && !key.starts_with("dialog-") => {
                    tx.focus(key, true);
                }
                _ => {
                    self.pending_focus = Some("page-surface".to_string());
                    tx.focus("page-surface", true);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use solene_core::{LoadState, RequestId, ViewId};
    use solene_engine::{
        Engine, EngineCapabilities, EngineError, EngineEvent, EngineReply, WakeCallback,
    };

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct FakeEngine {
        commands: CommandLog,
        events: EventQueue,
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

    fn fake_state() -> (State, CommandLog, EventQueue) {
        let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
        let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
        let engine = FakeEngine {
            commands: Arc::clone(&commands),
            events: Arc::clone(&events),
        };
        (State::for_test(Box::new(engine)), commands, events)
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn queue(events: &EventQueue, event: EngineEvent) {
        events.lock().unwrap().push_back(event);
    }

    fn runtime(state: State) -> Runtime<State> {
        Runtime::new(
            state,
            crate::view::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        )
    }

    #[test]
    fn popup_request_accepts_and_opens_a_tab_on_view_created_reply() {
        let (mut state, commands, events) = fake_state();
        let opener_tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(opener_tab, Some(ViewId::new(3)));

        queue(
            &events,
            EngineEvent::PopupRequested {
                popup_id: RequestId::new(12),
                opener: Some(ViewId::new(3)),
                url: "https://example.com/popup".to_string(),
                activate: true,
                is_popup: false,
            },
        );
        assert!(!state.drain_engine());
        let sent = take_commands(&commands);
        let answer_request = match sent.as_slice() {
            [
                EngineCommand::AnswerPopup {
                    request_id,
                    popup_id,
                    accept,
                },
            ] => {
                assert_eq!(*popup_id, RequestId::new(12));
                assert!(*accept, "phase 2 accepts popup requests");
                *request_id
            }
            other => panic!("expected one AnswerPopup, got {other:?}"),
        };

        let before = state.browser.tabs.len();
        queue(
            &events,
            EngineEvent::Reply {
                request_id: answer_request,
                reply: Ok(EngineReply::ViewCreated {
                    view_id: ViewId::new(42),
                }),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.browser.tabs.len(), before + 1);
        let active = state.browser.active_tab_id().unwrap();
        let tab = state.browser.tab(active).unwrap();
        assert_eq!(tab.url, "https://example.com/popup");
        assert_eq!(tab.title, "example.com");
        assert_eq!(tab.view, Some(ViewId::new(42)));
        assert_eq!(tab.navigation.load, LoadState::Loading { progress: None });
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::Resize { view_id, viewport, .. }
                if *view_id == ViewId::new(42) && *viewport == state.viewport
        )));
    }

    #[test]
    fn background_popup_keeps_the_active_tab_and_inherits_private() {
        let (mut state, commands, events) = fake_state();
        let opener_tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(opener_tab, Some(ViewId::new(3)));
        if let Some(tab) = state.browser.tab_mut(opener_tab) {
            tab.private = true;
        }

        queue(
            &events,
            EngineEvent::PopupRequested {
                popup_id: RequestId::new(13),
                opener: Some(ViewId::new(3)),
                url: "https://example.com/background".to_string(),
                activate: false,
                is_popup: false,
            },
        );
        state.drain_engine();
        let sent = take_commands(&commands);
        let answer_request = match sent.as_slice() {
            [EngineCommand::AnswerPopup { request_id, .. }] => *request_id,
            other => panic!("expected one AnswerPopup, got {other:?}"),
        };
        queue(
            &events,
            EngineEvent::Reply {
                request_id: answer_request,
                reply: Ok(EngineReply::ViewCreated {
                    view_id: ViewId::new(43),
                }),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.browser.active_tab_id(), Some(opener_tab));
        let opened = state
            .browser
            .tabs
            .iter()
            .find(|tab| tab.view == Some(ViewId::new(43)))
            .expect("background popup tab");
        assert!(opened.private);
        assert_eq!(opened.url, "https://example.com/background");
        assert_eq!(opened.title, "example.com");
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::Resize { view_id, .. } if *view_id == ViewId::new(43)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetVisible { view_id, visible: false, .. }
                if *view_id == ViewId::new(43)
        )));
    }

    #[test]
    fn page_copy_and_cut_send_selection_commands_for_the_active_view() {
        let (mut state, commands, _events) = fake_state();
        state.request_page_copy();
        state.request_page_cut();
        assert!(take_commands(&commands).is_empty());

        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(5)));
        state.request_page_copy();
        state.request_page_cut();
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [
                EngineCommand::CopySelection { view_id: copy_view, .. },
                EngineCommand::CutSelection { view_id: cut_view, .. },
            ] if *copy_view == ViewId::new(5) && *cut_view == ViewId::new(5)
        ));
    }

    #[test]
    fn dialog_queue_shows_one_dialog_and_answers_in_order() {
        let (mut state, commands, events) = fake_state();
        state.focused_key = Some("address-input".to_string());
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(21),
                view_id: ViewId::new(3),
                kind: DialogKind::Prompt,
                message: "Name?".to_string(),
                default_text: "Ada".to_string(),
            },
        );
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(22),
                view_id: ViewId::new(3),
                kind: DialogKind::Confirm,
                message: "Continue?".to_string(),
                default_text: String::new(),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.basics.dialogs.len(), 2);
        assert_eq!(state.pending_focus.as_deref(), Some("dialog-input"));
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("dialog-card").is_some());
        assert!(rt.find("dialog-input").is_some());
        assert_eq!(rt.state.current_dialog_input_mut().text, "Ada");

        rt.update(|s, _| {
            s.current_dialog_input_mut().text = "Grace".to_string();
        });
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::AnswerDialog { dialog_id, accept, text, .. }]
                if *dialog_id == RequestId::new(21)
                    && *accept
                    && text.as_deref() == Some("Grace")
        ));
        assert_eq!(rt.state.basics.dialogs.len(), 1);
        assert!(rt.find("dialog-input").is_none());
        assert!(rt.find("dialog-cancel").is_some());
        assert_eq!(rt.state.pending_focus.as_deref(), Some("dialog-ok"));

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::AnswerDialog { dialog_id, accept: false, text: None, .. }]
                if *dialog_id == RequestId::new(22)
        ));
        assert!(rt.state.basics.dialogs.is_empty());
        rt.frame(0.0);
        assert!(rt.find("dialog-card").is_none());
        let focused = rt
            .elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key);
        assert_eq!(focused.as_deref(), Some("address-input"));
    }

    #[test]
    fn alert_closes_on_escape_without_a_cancel_button() {
        let (mut state, commands, events) = fake_state();
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(31),
                view_id: ViewId::new(3),
                kind: DialogKind::Alert,
                message: "Hello".to_string(),
                default_text: String::new(),
            },
        );
        assert!(state.drain_engine());
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("dialog-ok").is_some());
        assert!(rt.find("dialog-cancel").is_none());
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::AnswerDialog { dialog_id, accept: true, text: None, .. }]
                if *dialog_id == RequestId::new(31)
        ));
        assert!(rt.state.basics.dialogs.is_empty());
        rt.frame(0.0);
        let focused = rt
            .elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key);
        assert_eq!(focused.as_deref(), Some("page-surface"));
    }

    #[test]
    fn clipboard_change_queues_a_system_clipboard_write() {
        let (mut state, _commands, _events) = fake_state();
        assert!(state.on_clipboard_changed(ViewId::new(3), "copied".to_string()));
        assert_eq!(
            state.basics.clipboard_writes.back().map(String::as_str),
            Some("copied")
        );
        let mut rt = runtime(state);
        rt.update(|s, tx| s.flush_basics_side_effects(tx));
        assert!(rt.state.basics.clipboard_writes.is_empty());
        let copied = rt
            .take_copy_request()
            .expect("system clipboard copy request");
        assert_eq!(copied.content().text(), "copied");
    }

    #[test]
    fn system_clipboard_changes_are_mirrored_to_the_engine() {
        let (state, commands, _events) = fake_state();
        let mut rt = runtime(state);
        rt.update(|s, tx| s.sync_clipboard_from_system(tx));
        let reads = rt.take_clipboard_read_requests();
        assert_eq!(reads.len(), 1);
        assert!(rt.complete_clipboard_read(reads[0].id, ClipboardContent::new("outside text")));
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::SetClipboardText { text, .. }] if text == "outside text"
        ));
    }

    #[test]
    fn first_poll_and_clipboard_hook_mirror_system_clipboard() {
        let (state, commands, _events) = fake_state();
        let mut rt = runtime(state);
        rt.poll = Some(crate::state::poll_state);
        rt.frame(0.0);
        let reads = rt.take_clipboard_read_requests();
        assert_eq!(reads.len(), 1, "the first poll primes the engine clipboard");
        assert!(rt.complete_clipboard_read(reads[0].id, ClipboardContent::new("initial")));
        rt.frame(0.0);

        rt.update(crate::state::app_clipboard_change_hook);
        let reads = rt.take_clipboard_read_requests();
        assert_eq!(reads.len(), 1, "the OS clipboard hook reads the new text");
        assert!(rt.complete_clipboard_read(reads[0].id, ClipboardContent::new("changed")));
        rt.frame(0.0);

        let sent = take_commands(&commands);
        let texts: Vec<&str> = sent
            .iter()
            .filter_map(|command| match command {
                EngineCommand::SetClipboardText { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["initial", "changed"]);
    }

    #[test]
    fn page_paste_reads_the_system_clipboard_then_sends_paste_to_the_active_view() {
        let (mut state, commands, _events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(tab, Some(ViewId::new(8)));
        state.on_page_focus_change(true);
        assert_eq!(state.active_page_view(), Some(ViewId::new(8)));
        assert!(state.page_can_receive_clipboard_action(ViewId::new(8)));
        let _ = take_commands(&commands);
        let mut rt = runtime(state);
        rt.update(|s, tx| s.request_page_paste(tx));
        let reads = rt.take_clipboard_read_requests();
        assert_eq!(reads.len(), 1);
        assert!(rt.complete_clipboard_read(reads[0].id, ClipboardContent::new("from system")));
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [
                EngineCommand::SetClipboardText { text, .. },
                EngineCommand::PasteFromClipboard { view_id, .. },
            ] if text == "from system" && *view_id == ViewId::new(8)
        ));
    }

    #[test]
    fn failed_load_with_certificate_message_shows_security_error_page() {
        let (mut state, _commands, events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(7)));
        queue(
            &events,
            EngineEvent::LoadFailed {
                view_id: ViewId::new(7),
                url: "https://self-signed.invalid/".to_string(),
                message: "Can’t connect securely to self-signed.invalid".to_string(),
            },
        );
        assert!(state.drain_engine());
        let message = match &state.browser.tab(tab).unwrap().navigation.load {
            LoadState::Failed { message } => message.clone(),
            other => panic!("expected Failed, got {other:?}"),
        };
        assert_eq!(message, "Can’t connect securely to self-signed.invalid");
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("error-page").is_some());
        assert!(rt.find("error-heading").is_some());
        assert!(rt.find("error-detail").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("error-heading")
                && node
                    .label()
                    .is_some_and(|label| label.contains("secure connection"))
        }));
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("self-signed.invalid"))
        }));
    }

    #[test]
    fn stale_paste_is_not_sent_after_switching_tabs() {
        let (mut state, commands, _events) = fake_state();
        let first = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(first) {
            tab.url = "https://first.example/".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(first, Some(ViewId::new(8)));
        state.on_page_focus_change(true);
        let second = state.browser.new_tab("https://second.example/", "Second");
        if let Some(tab) = state.browser.tab_mut(second) {
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(second, Some(ViewId::new(9)));
        state.sync_view_state();
        let _ = take_commands(&commands);

        let mut rt = runtime(state);
        rt.update(|s, tx| s.request_page_paste(tx));
        let reads = rt.take_clipboard_read_requests();
        assert_eq!(reads.len(), 1);
        rt.update(|s, _| s.select_tab(second));
        let _ = take_commands(&commands);
        assert!(rt.complete_clipboard_read(reads[0].id, ClipboardContent::new("late text")));
        rt.frame(0.0);
        assert!(
            take_commands(&commands).is_empty(),
            "late clipboard read must not edit the old or new tab"
        );
    }

    #[test]
    fn dialog_accessibility_exposes_modal_contents() {
        let (mut state, _commands, events) = fake_state();
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(41),
                view_id: ViewId::new(3),
                kind: DialogKind::Prompt,
                message: "Name?".to_string(),
                default_text: "Ada".to_string(),
            },
        );
        assert!(state.drain_engine());
        let mut rt = runtime(state);
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        for key in ["dialog-card", "dialog-input", "dialog-ok", "dialog-cancel"] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.author_id() == Some(key)),
                "missing {key} in accessibility tree"
            );
        }
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("dialog-card")
                && node.label().is_some_and(|label| label.contains("Prompt"))
        }));
    }

    #[test]
    fn pruned_dialog_edit_target_does_not_panic_and_blocks_shortcuts() {
        let (mut state, _commands, events) = fake_state();
        let view_id = ViewId::new(3);
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(view_id));
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(51),
                view_id,
                kind: DialogKind::Prompt,
                message: "Name?".to_string(),
                default_text: "Ada".to_string(),
            },
        );
        assert!(state.drain_engine());
        assert_eq!(state.basics.dialog_count(), 1);
        let mut tx = super::Tx::default();
        assert!(!crate::state::on_app_key(
            &mut state,
            &rune::KeyEvent {
                key: rune::Key::Command('w'),
                mods: rune::Mods {
                    cmd: true,
                    ctrl: true,
                    ..rune::Mods::NONE
                },
            },
            &mut tx,
        ));
        assert_eq!(
            state.browser.tabs.len(),
            1,
            "Ctrl+W is blocked while a modal dialog is open"
        );

        queue(&events, EngineEvent::ViewClosed { view_id });
        assert!(state.drain_engine());
        assert_eq!(state.basics.dialog_count(), 0);
        // An edit event queued before the rebuild must not panic now that the dialog is gone.
        state.current_dialog_input_mut().text = "discarded".to_string();
        assert_eq!(state.basics.dialog_count(), 0);
    }
}
