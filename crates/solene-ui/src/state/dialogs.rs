//! Dialogs, prompts, popups, clipboard sync and load errors for browser state.
//! Hooks are called from the state core.

use super::*;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use rune::{ClipboardContent, TextEdit, Tx};
use solene_core::{
    AuthId, ClipboardReadId, DownloadPathId, FilePickerId, PermissionId, RequestId, TabId, ViewId,
};
use solene_engine::{
    DialogKind, EngineCommand, EngineError, EngineReply, PermissionKind, PermissionOutcome,
    PermissionPromptKind,
};

pub(crate) const MAX_PICKER_ENTRIES: usize = 200;
pub(crate) const MAX_PICKER_SCAN_ENTRIES: usize = 2000;
const MAX_PICKER_PATH_LEN: usize = 4096;
const MAX_PICKER_SELECTION: usize = 256;

#[derive(Debug, Clone)]
pub(crate) struct PopupRequest {
    pub(crate) url: String,
    pub(crate) activate: bool,
    pub(crate) is_popup: bool,
    pub(crate) private: bool,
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
            _ => "dialog-ok",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PromptKind {
    ClipboardRead {
        read_id: ClipboardReadId,
    },
    BlockedPopup {
        url: String,
        activate: bool,
        private: bool,
    },
    Permission {
        permission_id: PermissionId,
        permission: PermissionKind,
        prompt_kind: PermissionPromptKind,
        is_file: bool,
        show_os_hint: bool,
        origin: String,
    },
    Authentication {
        auth_id: AuthId,
        url: String,
        navigates_top_level: bool,
    },
    FilePicker {
        picker_id: FilePickerId,
        allow_multiple: bool,
        accepted_types: String,
    },
    DownloadPath {
        path_id: DownloadPathId,
    },
    OpenDownload {
        path: String,
    },
}

/// A prompt raised by the browser chrome for a page. Modal prompts are shown
/// one at a time in front of everything; non-modal notices sit beside the page
/// and belong to their tab. The safe choice is always the default.
#[derive(Debug, Clone)]
pub(crate) struct Prompt {
    pub(crate) id: u64,
    pub(crate) kind: PromptKind,
    pub(crate) view_id: ViewId,
    pub(crate) tab_id: TabId,
    pub(crate) site: String,
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) safe_label: String,
    pub(crate) allow_label: String,
    /// Optional third choice (for example "Allow always" for permissions).
    pub(crate) extra_label: Option<String>,
    /// Origin-scoped key recorded when the user allows popups for this site.
    pub(crate) allow_key: String,
    pub(crate) modal: bool,
}

/// Which control the user chose on a prompt. `Safe` is the focused default,
/// `Allow`/`Extra` are the affirmative choices, and `Dismissed` is Escape or a
/// scrim click. `Cancelled` is used when the owning tab or view goes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PromptChoice {
    Safe,
    Allow,
    Extra,
    Dismissed,
    Cancelled,
}

struct AuthenticationInputs {
    username: TextEdit,
    password: TextEdit,
}

struct DownloadPathInput {
    path: TextEdit,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct FilePickerEntry {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
    pub(crate) is_dir: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct FilePickerState {
    pub(crate) dir: PathBuf,
    pub(crate) entries: Vec<FilePickerEntry>,
    pub(crate) selected: Vec<String>,
    pub(crate) error: Option<String>,
}

#[derive(Default)]
pub(crate) struct DialogsState {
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
    /// Shared prompts (clipboard, permissions, popups, downloads, extensions).
    prompts: Vec<Prompt>,
    next_prompt_id: u64,
    /// Focused UI key before the first modal prompt opened while no page dialog
    /// was active, restored when the last modal closes.
    focus_before_prompt: Option<String>,
    /// Per-prompt input state, keyed by `Prompt::id`. Cleared with the prompt.
    auth_inputs: HashMap<u64, AuthenticationInputs>,
    path_inputs: HashMap<u64, DownloadPathInput>,
    picker_states: HashMap<u64, FilePickerState>,
}

impl DialogsState {
    pub(crate) fn current_dialog(&self) -> Option<&PageDialog> {
        self.dialogs.front()
    }

    #[cfg(test)]
    pub(crate) fn dialog_count(&self) -> usize {
        self.dialogs.len()
    }

    pub(crate) fn current_prompt(&self) -> Option<&Prompt> {
        self.prompts.iter().find(|prompt| prompt.modal)
    }

    pub(crate) fn notice_for_tab(&self, tab_id: TabId) -> Option<&Prompt> {
        self.prompts
            .iter()
            .find(|prompt| !prompt.modal && prompt.tab_id == tab_id)
    }
}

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
        let opener_view = opener.or_else(|| self.active_view());
        let opener_tab = opener_view.and_then(|view| self.tab_for_view(view));
        let site = opener_tab
            .and_then(|tab_id| self.browser.tab(tab_id))
            .map(|tab| prompt_site_for(&tab.url))
            .unwrap_or_else(|| "Unknown site".to_string());
        let opener_url = opener_tab
            .and_then(|tab_id| self.browser.tab(tab_id))
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        if !crate::state::is_popup_url_allowed(&url, &opener_url) {
            let request_id = self.next_request();
            self.send_untracked(EngineCommand::AnswerPopup {
                request_id,
                popup_id,
                accept: false,
            });
            return false;
        }
        let private = opener_tab
            .and_then(|tab_id| self.browser.tab(tab_id))
            .is_some_and(|tab| tab.private);
        let site_key = popup_allow_key(&origin_key_for_url(&opener_url), private);
        const POPUP_GESTURE_WINDOW: std::time::Duration = std::time::Duration::from_millis(1500);
        let recent_action = opener_tab.is_some_and(|tab_id| {
            self.window_visible
                && self.window_focused
                && self.browser.active_tab_id() == Some(tab_id)
                && self
                    .user_action_at
                    .get(&tab_id)
                    .is_some_and(|at| at.elapsed() < POPUP_GESTURE_WINDOW)
        });
        let allowed = recent_action
            || self.popup_allowlist.contains(&site_key)
            || crate::parts::privacy::popups_allowed(self, &opener_url);
        if allowed {
            if recent_action && let Some(tab_id) = opener_tab {
                // One user gesture authorizes one popup, not a burst of popups.
                self.user_action_at.remove(&tab_id);
            }
            // The tab is created when the engine answers with the popup view's ID.
            let request_id = self.next_request();
            self.dialogs.popups.insert(
                request_id,
                PopupRequest {
                    url,
                    activate,
                    is_popup,
                    private,
                },
            );
            self.send_untracked(EngineCommand::AnswerPopup {
                request_id,
                popup_id,
                accept: true,
            });
            return false;
        }

        // No user action (and the site is not allowed): reject the popup and
        // show a small notice belonging to the opener tab.
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerPopup {
            request_id,
            popup_id,
            accept: false,
        });
        let (Some(view_id), Some(tab_id)) = (opener_view, opener_tab) else {
            return false;
        };
        if let Some(existing) = self
            .dialogs
            .prompts
            .iter_mut()
            .find(|prompt| !prompt.modal && prompt.tab_id == tab_id)
        {
            existing.kind = PromptKind::BlockedPopup {
                url,
                activate,
                private,
            };
            existing.site = site.clone();
            existing.title = "Popup blocked".to_string();
            existing.message = format!("{site} tried to open a popup. It was blocked.");
            existing.safe_label = "Keep blocked".to_string();
            existing.allow_label = "Allow for this site".to_string();
            existing.extra_label = None;
            existing.allow_key = popup_allow_key(&origin_key_for_url(&opener_url), private);
            return true;
        }
        let id = self.allocate_prompt_id();
        self.dialogs.prompts.push(Prompt {
            id,
            kind: PromptKind::BlockedPopup {
                url,
                activate,
                private,
            },
            view_id,
            tab_id,
            site: site.clone(),
            title: "Popup blocked".to_string(),
            message: format!("{site} tried to open a popup. It was blocked."),
            safe_label: "Keep blocked".to_string(),
            allow_label: "Allow for this site".to_string(),
            extra_label: None,
            allow_key: popup_allow_key(&origin_key_for_url(&opener_url), private),
            modal: false,
        });
        true
    }

    pub(crate) fn mark_user_action(&mut self) {
        if let Some(tab_id) = self.browser.active_tab_id() {
            self.user_action_at
                .insert(tab_id, std::time::Instant::now());
        }
    }

    fn allocate_prompt_id(&mut self) -> u64 {
        let id = self.dialogs.next_prompt_id.max(1);
        self.dialogs.next_prompt_id = id.saturating_add(1).max(1);
        id
    }

    fn push_modal_prompt(&mut self, prompt: Prompt) {
        let had_modal = self.dialogs.prompts.iter().any(|prompt| prompt.modal)
            || self.dialogs.current_dialog().is_some();
        if !had_modal {
            let previous = self
                .focused_key
                .clone()
                .or_else(|| self.address_focused.then(|| "address-input".to_string()));
            self.dialogs.focus_before_prompt = previous;
        }
        self.dialogs.prompts.push(prompt);
        self.restore_focus_after_modal_change(None);
    }

    /// Focus key that owns focus while any modal is open. The shared prompt
    /// overlay renders above page dialogs, so a modal prompt wins.
    fn modal_focus_key(&self) -> Option<String> {
        if self.dialogs.prompts.iter().any(|prompt| prompt.modal) {
            return Some("prompt-safe".to_string());
        }
        self.dialogs
            .current_dialog()
            .map(|dialog| dialog.initial_focus_key().to_string())
    }

    fn restore_focus_after_modal_change(&mut self, tx: Option<&mut Tx>) {
        if let Some(key) = self.modal_focus_key() {
            self.pending_focus = Some(key.clone());
            if let Some(tx) = tx {
                tx.focus(&key, true);
            }
            return;
        }
        let previous = self
            .dialogs
            .focus_before_prompt
            .take()
            .or_else(|| self.dialogs.focus_before_dialog.take());
        let key = match previous {
            Some(key)
                if !key.is_empty()
                    && !key.starts_with("prompt-")
                    && !key.starts_with("dialog-") =>
            {
                key
            }
            _ => "page-surface".to_string(),
        };
        self.pending_focus = Some(key.clone());
        if let Some(tx) = tx {
            tx.focus(&key, true);
        }
    }

    fn forget_prompt_inputs(&mut self, prompt_id: u64) {
        self.dialogs.auth_inputs.remove(&prompt_id);
        self.dialogs.path_inputs.remove(&prompt_id);
        self.dialogs.picker_states.remove(&prompt_id);
    }

    pub(crate) fn on_clipboard_read_requested(
        &mut self,
        read_id: ClipboardReadId,
        view_id: ViewId,
    ) -> bool {
        let Some(tab_id) = self.tab_for_view(view_id) else {
            self.answer_clipboard_read(read_id, false);
            return false;
        };
        if self.dialogs.prompts.iter().any(|prompt| {
            matches!(prompt.kind, PromptKind::ClipboardRead { read_id: existing } if existing == read_id)
        }) {
            return false;
        }
        let site = self
            .browser
            .tab(tab_id)
            .map(|tab| prompt_site_for(&tab.url))
            .unwrap_or_else(|| "Unknown site".to_string());
        let prompt = Prompt {
            id: self.allocate_prompt_id(),
            kind: PromptKind::ClipboardRead { read_id },
            view_id,
            tab_id,
            site: site.clone(),
            title: "Read your clipboard?".to_string(),
            message: format!("{site} wants to see the text on your clipboard."),
            safe_label: "Block".to_string(),
            allow_label: "Allow once".to_string(),
            extra_label: None,
            allow_key: String::new(),
            modal: true,
        };
        self.push_modal_prompt(prompt);
        true
    }

    pub(crate) fn current_prompt(&self) -> Option<&Prompt> {
        self.dialogs.current_prompt()
    }

    pub(crate) fn active_popup_notice(&self) -> Option<&Prompt> {
        let tab_id = self.browser.active_tab_id()?;
        self.dialogs.notice_for_tab(tab_id)
    }

    /// Dismiss the current modal prompt with its safe choice. For permission
    /// questions this is "Block"; for authentication, file pickers and download
    /// paths it cancels.
    pub(crate) fn dismiss_current_prompt(&mut self, tx: &mut Tx) {
        let _ = self.resolve_current_prompt_with(PromptChoice::Safe, tx);
    }

    pub(crate) fn allow_current_prompt(&mut self, tx: &mut Tx) {
        let _ = self.resolve_current_prompt_with(PromptChoice::Allow, tx);
    }

    pub(crate) fn allow_always_current_prompt(&mut self, tx: &mut Tx) {
        let _ = self.resolve_current_prompt_with(PromptChoice::Extra, tx);
    }

    /// Escape or a scrim press: leave the decision undecided where the engine
    /// distinguishes that from the safe explicit answer.
    pub(crate) fn cancel_current_prompt(&mut self, tx: &mut Tx) {
        let _ = self.resolve_current_prompt_with(PromptChoice::Dismissed, tx);
    }

    fn resolve_current_prompt_with(&mut self, choice: PromptChoice, tx: &mut Tx) -> bool {
        let Some(index) = self.dialogs.prompts.iter().position(|prompt| prompt.modal) else {
            return false;
        };
        let prompt = self.dialogs.prompts[index].clone();
        if matches!(choice, PromptChoice::Allow | PromptChoice::Extra)
            && !self.validate_prompt_allow(&prompt)
        {
            return false;
        }
        let prompt = self.dialogs.prompts.remove(index);
        self.apply_prompt_decision(&prompt, choice);
        self.restore_focus_after_modal_change(Some(tx));
        true
    }

    fn validate_prompt_allow(&mut self, prompt: &Prompt) -> bool {
        match &prompt.kind {
            PromptKind::FilePicker { .. } => {
                let has_selection = self
                    .dialogs
                    .picker_states
                    .get(&prompt.id)
                    .is_some_and(|picker| !picker.selected.is_empty());
                if !has_selection
                    && let Some(picker) = self.dialogs.picker_states.get_mut(&prompt.id)
                {
                    picker.error = Some("Choose a file first.".to_string());
                }
                has_selection
            }
            PromptKind::DownloadPath { .. } => {
                let Some(input) = self.dialogs.path_inputs.get_mut(&prompt.id) else {
                    return false;
                };
                let path = input.path.text.as_str();
                let error = if path.trim().is_empty() {
                    Some("Enter a path to save the download.".to_string())
                } else if path.contains('\0') {
                    Some("The path cannot contain NUL bytes.".to_string())
                } else if !path.starts_with('/') {
                    Some("Enter an absolute path.".to_string())
                } else if path.len() > MAX_PICKER_PATH_LEN {
                    Some("The path is too long.".to_string())
                } else {
                    None
                };
                input.error = error;
                input.path.text.starts_with('/')
                    && !input.path.text.contains('\0')
                    && !input.path.text.trim().is_empty()
                    && input.path.text.len() <= MAX_PICKER_PATH_LEN
            }
            PromptKind::Permission {
                prompt_kind: PermissionPromptKind::SystemDeniedNotice,
                ..
            } => false,
            PromptKind::ClipboardRead { .. }
            | PromptKind::BlockedPopup { .. }
            | PromptKind::Permission { .. }
            | PromptKind::Authentication { .. }
            | PromptKind::OpenDownload { .. } => true,
        }
    }

    pub(crate) fn dismiss_blocked_popup(&mut self, tab_id: TabId) -> bool {
        let Some(index) = self
            .dialogs
            .prompts
            .iter()
            .position(|prompt| !prompt.modal && prompt.tab_id == tab_id)
        else {
            return false;
        };
        let prompt = self.dialogs.prompts.remove(index);
        self.apply_prompt_decision(&prompt, PromptChoice::Safe);
        self.restore_focus_after_popup_notice(&prompt);
        true
    }

    pub(crate) fn allow_blocked_popup(&mut self, tab_id: TabId, tx: &mut Tx) -> bool {
        let Some(index) = self
            .dialogs
            .prompts
            .iter()
            .position(|prompt| !prompt.modal && prompt.tab_id == tab_id)
        else {
            return false;
        };
        let prompt = self.dialogs.prompts.remove(index);
        self.apply_prompt_decision(&prompt, PromptChoice::Allow);
        self.restore_focus_after_popup_notice(&prompt);
        let _ = tx;
        true
    }

    fn restore_focus_after_popup_notice(&mut self, prompt: &Prompt) {
        let focus_was_in_notice = self
            .focused_key
            .as_deref()
            .is_some_and(|key| key.starts_with("popup-"));
        if focus_was_in_notice || self.browser.active_tab_id() == Some(prompt.tab_id) {
            self.pending_focus = Some(
                self.modal_focus_key()
                    .unwrap_or_else(|| "page-surface".to_string()),
            );
        }
    }

    fn apply_prompt_decision(&mut self, prompt: &Prompt, choice: PromptChoice) {
        let auth_inputs = self.dialogs.auth_inputs.remove(&prompt.id);
        let path_input = self.dialogs.path_inputs.remove(&prompt.id);
        let picker_state = self.dialogs.picker_states.remove(&prompt.id);
        match &prompt.kind {
            PromptKind::ClipboardRead { read_id } => {
                let accept = matches!(choice, PromptChoice::Allow | PromptChoice::Extra);
                self.answer_clipboard_read(*read_id, accept);
            }
            PromptKind::BlockedPopup {
                url,
                activate,
                private,
            } => {
                if choice != PromptChoice::Allow {
                    return;
                }
                self.popup_allowlist.insert(prompt.allow_key.clone());
                if url.trim().is_empty()
                    || !crate::state::is_popup_url_allowed(url, &prompt.allow_key)
                {
                    return;
                }
                let tab_id = self.browser.new_tab("", "New Tab");
                if *private && let Some(tab) = self.browser.tab_mut(tab_id) {
                    tab.private = true;
                }
                let title = crate::state::fallback_title(url);
                if !title.is_empty()
                    && let Some(tab) = self.browser.tab_mut(tab_id)
                {
                    tab.title = title;
                }
                self.place_new_tab(tab_id, self.browser.active_tab_id());
                if *activate {
                    self.select_tab(tab_id);
                }
                self.navigate_tab(tab_id, url.clone());
            }
            PromptKind::Permission {
                permission_id,
                prompt_kind,
                ..
            } => {
                let outcome = if *prompt_kind == PermissionPromptKind::SystemDeniedNotice {
                    if choice == PromptChoice::Cancelled {
                        PermissionOutcome::Cancelled
                    } else {
                        PermissionOutcome::Dismissed
                    }
                } else {
                    match choice {
                        PromptChoice::Allow => PermissionOutcome::AllowOnce,
                        PromptChoice::Extra => PermissionOutcome::AllowAlways,
                        PromptChoice::Safe => PermissionOutcome::Block,
                        PromptChoice::Dismissed => PermissionOutcome::Dismissed,
                        PromptChoice::Cancelled => PermissionOutcome::Cancelled,
                    }
                };
                self.answer_permission(*permission_id, outcome);
            }
            PromptKind::Authentication { auth_id, .. } => {
                let accept = matches!(choice, PromptChoice::Allow | PromptChoice::Extra);
                let (username, password) = if accept {
                    match auth_inputs {
                        Some(mut form) => (
                            strip_nul(std::mem::take(&mut form.username.text)),
                            strip_nul(std::mem::take(&mut form.password.text)),
                        ),
                        None => (String::new(), String::new()),
                    }
                } else {
                    (String::new(), String::new())
                };
                let request_id = self.next_request();
                self.send_untracked(EngineCommand::AnswerAuthentication {
                    request_id,
                    auth_id: *auth_id,
                    accept,
                    username,
                    password,
                });
            }
            PromptKind::FilePicker { picker_id, .. } => {
                let paths = if matches!(choice, PromptChoice::Allow | PromptChoice::Extra) {
                    picker_state
                        .map(|picker| picker.selected)
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let request_id = self.next_request();
                self.send_untracked(EngineCommand::AnswerFilePicker {
                    request_id,
                    picker_id: *picker_id,
                    paths,
                });
            }
            PromptKind::DownloadPath { path_id } => {
                let path = if matches!(choice, PromptChoice::Allow | PromptChoice::Extra) {
                    path_input
                        .map(|mut input| std::mem::take(&mut input.path.text))
                        .filter(|path| valid_download_path(path))
                } else {
                    None
                };
                let request_id = self.next_request();
                self.send_untracked(EngineCommand::AnswerDownloadPath {
                    request_id,
                    path_id: *path_id,
                    path,
                });
            }
            PromptKind::OpenDownload { path } => {
                if matches!(choice, PromptChoice::Allow | PromptChoice::Extra) {
                    self.open_download_location(Path::new(path));
                }
            }
        }
    }

    fn answer_permission(&mut self, permission_id: PermissionId, outcome: PermissionOutcome) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerPermission {
            request_id,
            permission_id,
            outcome,
        });
    }

    fn answer_clipboard_read(&mut self, read_id: ClipboardReadId, accept: bool) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerClipboardRead {
            request_id,
            read_id,
            accept,
        });
    }

    fn remove_prompt_without_answer(&mut self, index: usize) -> bool {
        let current_id = self.dialogs.current_prompt().map(|prompt| prompt.id);
        let prompt = self.dialogs.prompts.remove(index);
        self.forget_prompt_inputs(prompt.id);
        if current_id == Some(prompt.id) {
            self.restore_focus_after_modal_change(None);
        }
        true
    }

    /// Close prompts and notices that belong to a view whose page navigated
    /// away, crashed or closed. Pending engine questions are cancelled safely.
    pub(crate) fn prune_view_prompts(&mut self, view_id: ViewId) -> bool {
        if !self
            .dialogs
            .prompts
            .iter()
            .any(|prompt| prompt.view_id == view_id)
        {
            return false;
        }
        let current_removed = self
            .dialogs
            .current_prompt()
            .is_some_and(|prompt| prompt.view_id == view_id);
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        for prompt in self.dialogs.prompts.drain(..) {
            if prompt.view_id == view_id {
                removed.push(prompt);
            } else {
                kept.push(prompt);
            }
        }
        self.dialogs.prompts = kept;
        for prompt in removed {
            self.apply_prompt_decision(&prompt, PromptChoice::Cancelled);
        }
        if current_removed {
            self.restore_focus_after_modal_change(None);
        }
        true
    }

    pub(crate) fn prune_all_prompts(&mut self) {
        let prompts: Vec<Prompt> = std::mem::take(&mut self.dialogs.prompts);
        for prompt in prompts {
            self.apply_prompt_decision(&prompt, PromptChoice::Cancelled);
        }
        self.dialogs.auth_inputs.clear();
        self.dialogs.path_inputs.clear();
        self.dialogs.picker_states.clear();
        self.restore_focus_after_modal_change(None);
    }

    pub(crate) fn prune_tab_prompts(&mut self, tab_id: TabId) -> bool {
        if !self
            .dialogs
            .prompts
            .iter()
            .any(|prompt| prompt.tab_id == tab_id)
        {
            return false;
        }
        let current_removed = self
            .dialogs
            .current_prompt()
            .is_some_and(|prompt| prompt.tab_id == tab_id);
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        for prompt in self.dialogs.prompts.drain(..) {
            if prompt.tab_id == tab_id {
                removed.push(prompt);
            } else {
                kept.push(prompt);
            }
        }
        self.dialogs.prompts = kept;
        for prompt in removed {
            self.apply_prompt_decision(&prompt, PromptChoice::Cancelled);
        }
        if current_removed {
            self.restore_focus_after_modal_change(None);
        }
        true
    }

    pub(crate) fn on_permission_requested(
        &mut self,
        request: solene_engine::PermissionRequest,
    ) -> bool {
        let Some(tab_id) = self.tab_for_view(request.view_id) else {
            self.answer_permission(request.permission_id, PermissionOutcome::Cancelled);
            return false;
        };
        if self.dialogs.prompts.iter().any(|prompt| {
            matches!(
                &prompt.kind,
                PromptKind::Permission { permission_id, .. } if *permission_id == request.permission_id
            )
        }) {
            return false;
        }
        let tab_url = self
            .browser
            .tab(tab_id)
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        let site = permission_site_for(&request, &tab_url);
        let (title, message, safe_label, allow_label, extra_label) =
            if request.kind == PermissionPromptKind::SystemDeniedNotice {
                (
                    "Permission blocked by your system".to_string(),
                    format!(
                        "Your system blocks {site} from using your {}.",
                        request.permission.label()
                    ),
                    "Close".to_string(),
                    String::new(),
                    None,
                )
            } else {
                let (title, mut message) = match request.permission {
                    PermissionKind::Notifications => (
                        "Allow notifications?".to_string(),
                        format!("{site} wants to send you notifications."),
                    ),
                    other => (
                        format!("Allow {} access?", other.label()),
                        format!("{site} wants to use your {}.", other.label()),
                    ),
                };
                if request.show_os_hint {
                    message.push_str(" Your system may ask for permission.");
                }
                (
                    title,
                    message,
                    "Block".to_string(),
                    "Allow once".to_string(),
                    Some("Allow always".to_string()),
                )
            };
        let id = self.allocate_prompt_id();
        let prompt = Prompt {
            id,
            kind: PromptKind::Permission {
                permission_id: request.permission_id,
                permission: request.permission,
                prompt_kind: request.kind,
                is_file: request.is_file,
                show_os_hint: request.show_os_hint,
                origin: request.origin,
            },
            view_id: request.view_id,
            tab_id,
            site,
            title,
            message,
            safe_label,
            allow_label,
            extra_label,
            allow_key: String::new(),
            modal: true,
        };
        self.push_modal_prompt(prompt);
        true
    }

    pub(crate) fn on_permission_cancelled(
        &mut self,
        permission_id: PermissionId,
        view_id: ViewId,
    ) -> bool {
        let Some(index) = self.dialogs.prompts.iter().position(|prompt| {
            prompt.view_id == view_id
                && matches!(
                    &prompt.kind,
                    PromptKind::Permission {
                        permission_id: existing,
                        ..
                    } if *existing == permission_id
                )
        }) else {
            return false;
        };
        self.remove_prompt_without_answer(index)
    }

    pub(crate) fn on_authentication_requested(
        &mut self,
        request: solene_engine::AuthenticationRequest,
    ) -> bool {
        let Some(tab_id) = self.tab_for_view(request.view_id) else {
            self.answer_authentication_cancel(request.auth_id);
            return false;
        };
        if self.dialogs.prompts.iter().any(|prompt| {
            matches!(
                &prompt.kind,
                PromptKind::Authentication { auth_id, .. } if *auth_id == request.auth_id
            )
        }) {
            return false;
        }
        let tab_url = self
            .browser
            .tab(tab_id)
            .map(|tab| tab.url.clone())
            .unwrap_or_default();
        let host = authentication_host_for(&request.url, &tab_url);
        let top_host = prompt_site_for(&tab_url);
        let id = self.allocate_prompt_id();
        self.dialogs.auth_inputs.insert(
            id,
            AuthenticationInputs {
                username: TextEdit::default(),
                password: TextEdit::default(),
            },
        );
        let message = if !request.navigates_top_level {
            format!(
                "An embedded frame or subresource on {top_host} is requesting a username and password for {host}."
            )
        } else {
            format!("The server at {host} requires a username and password.")
        };
        let prompt = Prompt {
            id,
            kind: PromptKind::Authentication {
                auth_id: request.auth_id,
                url: request.url,
                navigates_top_level: request.navigates_top_level,
            },
            view_id: request.view_id,
            tab_id,
            site: host.clone(),
            title: format!("Sign in to {host}"),
            message,
            safe_label: "Cancel".to_string(),
            allow_label: "Sign in".to_string(),
            extra_label: None,
            allow_key: String::new(),
            modal: true,
        };
        self.push_modal_prompt(prompt);
        true
    }

    pub(crate) fn on_authentication_cancelled(&mut self, auth_id: AuthId, view_id: ViewId) -> bool {
        let Some(index) = self.dialogs.prompts.iter().position(|prompt| {
            prompt.view_id == view_id
                && matches!(
                    &prompt.kind,
                    PromptKind::Authentication { auth_id: existing, .. } if *existing == auth_id
                )
        }) else {
            return false;
        };
        self.remove_prompt_without_answer(index)
    }

    pub(crate) fn on_file_picker_requested(
        &mut self,
        request: solene_engine::FilePickerRequest,
    ) -> bool {
        let Some(tab_id) = self.tab_for_view(request.view_id) else {
            self.answer_file_picker_cancel(request.picker_id);
            return false;
        };
        if self.dialogs.prompts.iter().any(|prompt| {
            matches!(
                &prompt.kind,
                PromptKind::FilePicker { picker_id, .. } if *picker_id == request.picker_id
            )
        }) {
            return false;
        }
        let site = self
            .browser
            .tab(tab_id)
            .map(|tab| prompt_site_for(&tab.url))
            .unwrap_or_else(|| "Unknown site".to_string());
        let dir = default_picker_dir();
        let (entries, error) = match list_picker_directory(&dir) {
            Ok(entries) => (entries, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        let id = self.allocate_prompt_id();
        self.dialogs.picker_states.insert(
            id,
            FilePickerState {
                dir,
                entries,
                selected: Vec::new(),
                error,
            },
        );
        let (title, message) = if request.allow_multiple {
            (
                "Choose files".to_string(),
                format!("{site} wants to upload files."),
            )
        } else {
            (
                "Choose a file".to_string(),
                format!("{site} wants to upload a file."),
            )
        };
        let prompt = Prompt {
            id,
            kind: PromptKind::FilePicker {
                picker_id: request.picker_id,
                allow_multiple: request.allow_multiple,
                accepted_types: request.accepted_types,
            },
            view_id: request.view_id,
            tab_id,
            site,
            title,
            message,
            safe_label: "Cancel".to_string(),
            allow_label: "Open".to_string(),
            extra_label: None,
            allow_key: String::new(),
            modal: true,
        };
        self.push_modal_prompt(prompt);
        true
    }

    pub(crate) fn show_open_download_prompt(
        &mut self,
        path: String,
        assessment: crate::state::DownloadRiskAssessment,
    ) {
        let id = self.allocate_prompt_id();
        let (title, allow_label, message) = if assessment.high_risk {
            let details = assessment.reasons.join(" ");
            (
                format!("Warning: open {}?", assessment.display_name),
                "Open anyway".to_string(),
                format!("{details} Only open files from sources you trust. Path: {path}"),
            )
        } else {
            (
                format!("Open {}?", assessment.display_name),
                "Open file".to_string(),
                format!(
                    "Solene will hand this downloaded file to your desktop handler (xdg-open). Only open files you trust. Path: {path}"
                ),
            )
        };
        let prompt = Prompt {
            id,
            kind: PromptKind::OpenDownload { path },
            view_id: ViewId::new(0),
            tab_id: TabId::new(0),
            site: "Downloads".to_string(),
            title,
            message,
            safe_label: "Cancel".to_string(),
            allow_label,
            extra_label: None,
            allow_key: String::new(),
            modal: true,
        };
        self.push_modal_prompt(prompt);
    }

    pub(crate) fn show_download_path_prompt(
        &mut self,
        path_id: DownloadPathId,
        suggested_path: String,
    ) -> bool {
        if self.dialogs.prompts.iter().any(|prompt| {
            matches!(
                &prompt.kind,
                PromptKind::DownloadPath { path_id: existing } if *existing == path_id
            )
        }) {
            return false;
        }
        let id = self.allocate_prompt_id();
        self.dialogs.path_inputs.insert(
            id,
            DownloadPathInput {
                path: TextEdit::new(suggested_path.clone()),
                error: None,
            },
        );
        let suggested_name = Path::new(&suggested_path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        let message = if suggested_name.is_empty() {
            "Choose where to save this download.".to_string()
        } else {
            format!("Choose where to save “{suggested_name}”.")
        };
        let prompt = Prompt {
            id,
            kind: PromptKind::DownloadPath { path_id },
            view_id: ViewId::new(0),
            tab_id: TabId::new(0),
            site: "Solene".to_string(),
            title: "Save download as".to_string(),
            message,
            safe_label: "Cancel".to_string(),
            allow_label: "Save".to_string(),
            extra_label: None,
            allow_key: String::new(),
            modal: true,
        };
        self.push_modal_prompt(prompt);
        true
    }

    fn answer_authentication_cancel(&mut self, auth_id: AuthId) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerAuthentication {
            request_id,
            auth_id,
            accept: false,
            username: String::new(),
            password: String::new(),
        });
    }

    fn answer_file_picker_cancel(&mut self, picker_id: FilePickerId) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerFilePicker {
            request_id,
            picker_id,
            paths: Vec::new(),
        });
    }

    pub(crate) fn current_auth_username(&self) -> Option<&TextEdit> {
        let prompt = self.dialogs.current_prompt()?;
        if !matches!(prompt.kind, PromptKind::Authentication { .. }) {
            return None;
        }
        self.dialogs
            .auth_inputs
            .get(&prompt.id)
            .map(|inputs| &inputs.username)
    }

    pub(crate) fn current_auth_username_mut(&mut self) -> Option<&mut TextEdit> {
        let id = {
            let prompt = self.dialogs.current_prompt()?;
            if !matches!(prompt.kind, PromptKind::Authentication { .. }) {
                return None;
            }
            prompt.id
        };
        self.dialogs
            .auth_inputs
            .get_mut(&id)
            .map(|inputs| &mut inputs.username)
    }

    pub(crate) fn current_auth_password(&self) -> Option<&TextEdit> {
        let prompt = self.dialogs.current_prompt()?;
        if !matches!(prompt.kind, PromptKind::Authentication { .. }) {
            return None;
        }
        self.dialogs
            .auth_inputs
            .get(&prompt.id)
            .map(|inputs| &inputs.password)
    }

    pub(crate) fn current_auth_password_mut(&mut self) -> Option<&mut TextEdit> {
        let id = {
            let prompt = self.dialogs.current_prompt()?;
            if !matches!(prompt.kind, PromptKind::Authentication { .. }) {
                return None;
            }
            prompt.id
        };
        self.dialogs
            .auth_inputs
            .get_mut(&id)
            .map(|inputs| &mut inputs.password)
    }

    pub(crate) fn submit_authentication_prompt(&mut self, tx: &mut Tx) {
        self.allow_current_prompt(tx);
    }

    pub(crate) fn current_download_path_input(&self) -> Option<&TextEdit> {
        let prompt = self.dialogs.current_prompt()?;
        if !matches!(prompt.kind, PromptKind::DownloadPath { .. }) {
            return None;
        }
        self.dialogs
            .path_inputs
            .get(&prompt.id)
            .map(|input| &input.path)
    }

    pub(crate) fn current_download_path_input_mut(&mut self) -> Option<&mut TextEdit> {
        let id = {
            let prompt = self.dialogs.current_prompt()?;
            if !matches!(prompt.kind, PromptKind::DownloadPath { .. }) {
                return None;
            }
            prompt.id
        };
        self.dialogs
            .path_inputs
            .get_mut(&id)
            .map(|input| &mut input.path)
    }

    pub(crate) fn current_download_path_error(&self) -> Option<&str> {
        let prompt = self.dialogs.current_prompt()?;
        if !matches!(prompt.kind, PromptKind::DownloadPath { .. }) {
            return None;
        }
        self.dialogs
            .path_inputs
            .get(&prompt.id)
            .and_then(|input| input.error.as_deref())
    }

    pub(crate) fn clear_current_download_path_error(&mut self) {
        let id = {
            let Some(prompt) = self.dialogs.current_prompt() else {
                return;
            };
            if !matches!(prompt.kind, PromptKind::DownloadPath { .. }) {
                return;
            }
            prompt.id
        };
        if let Some(input) = self.dialogs.path_inputs.get_mut(&id) {
            input.error = None;
        }
    }

    fn current_picker_prompt(&self) -> Option<(u64, bool)> {
        let prompt = self.dialogs.current_prompt()?;
        match &prompt.kind {
            PromptKind::FilePicker { allow_multiple, .. } => Some((prompt.id, *allow_multiple)),
            _ => None,
        }
    }

    pub(crate) fn current_file_picker(&self) -> Option<&FilePickerState> {
        let (id, _) = self.current_picker_prompt()?;
        self.dialogs.picker_states.get(&id)
    }

    pub(crate) fn file_picker_navigate_to(&mut self, path: &Path) -> bool {
        let Some((id, _)) = self.current_picker_prompt() else {
            return false;
        };
        let Some(state) = self.dialogs.picker_states.get_mut(&id) else {
            return false;
        };
        navigate_picker_to(state, path)
    }

    pub(crate) fn file_picker_go_up(&mut self) -> bool {
        let Some((id, _)) = self.current_picker_prompt() else {
            return false;
        };
        let parent = self
            .dialogs
            .picker_states
            .get(&id)
            .and_then(|state| state.dir.parent().map(Path::to_path_buf));
        let Some(parent) = parent else {
            return false;
        };
        if self
            .dialogs
            .picker_states
            .get(&id)
            .is_some_and(|state| state.dir == parent)
        {
            return false;
        }
        self.file_picker_navigate_to(&parent)
    }

    pub(crate) fn file_picker_select(&mut self, path: &Path) -> bool {
        let Some((id, allow_multiple)) = self.current_picker_prompt() else {
            return false;
        };
        let Some(path_str) = path.to_str() else {
            return false;
        };
        if path_str.is_empty() || path_str.len() > MAX_PICKER_PATH_LEN || path_str.contains('\0') {
            return false;
        }
        let Some(state) = self.dialogs.picker_states.get_mut(&id) else {
            return false;
        };
        let Some(entry) = state
            .entries
            .iter()
            .find(|entry| entry.path.as_path() == path && !entry.is_dir)
        else {
            return false;
        };
        let Some(path_string) = entry.path.to_str().map(str::to_string) else {
            return false;
        };
        if allow_multiple {
            if let Some(index) = state.selected.iter().position(|item| item == &path_string) {
                state.selected.remove(index);
            } else if state.selected.len() < MAX_PICKER_SELECTION {
                state.selected.push(path_string);
            }
        } else {
            state.selected.clear();
            state.selected.push(path_string);
        }
        true
    }

    pub(crate) fn on_clipboard_changed(&mut self, _view_id: ViewId, text: String) -> bool {
        // The page wrote the clipboard (copy/cut or navigator.clipboard.writeText).
        // Echo it to the system clipboard on the next frame's Tx.
        self.dialogs.clipboard_writes.push_back(text);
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
        let was_empty = self.dialogs.dialogs.is_empty();
        let had_modal_prompt = self.dialogs.prompts.iter().any(|prompt| prompt.modal);
        let dialog = PageDialog::new(dialog_id, view_id, kind, message, default_text);
        let focus_key = dialog.initial_focus_key();
        self.dialogs.dialogs.push_back(dialog);
        if was_empty {
            if !had_modal_prompt {
                let previous = self
                    .focused_key
                    .clone()
                    .or_else(|| self.address_focused.then(|| "address-input".to_string()));
                self.dialogs.focus_before_dialog = previous;
                self.pending_focus = Some(focus_key.to_string());
            }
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
        let popup = self.dialogs.popups.remove(&request_id)?;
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
                let private = popup.private;
                if private && let Some(tab) = self.browser.tab_mut(tab_id) {
                    tab.private = true;
                }
                self.browser.set_view(tab_id, Some(view_id));
                self.push_resize_to_tab(tab_id, view_id);
                self.place_new_tab(tab_id, self.browser.active_tab_id());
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
        tx.read_clipboard(crate::shell::on_clipboard(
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
        ));
    }

    /// Drop queued dialogs that belonged to a view that closed or crashed, so
    /// the overlay never answers with a stale dialog ID. Restores focus if the
    /// visible dialog was among the removed ones.
    pub(crate) fn prune_view_dialogs(&mut self, view_id: ViewId) -> bool {
        if !self
            .dialogs
            .dialogs
            .iter()
            .any(|dialog| dialog.view_id == view_id)
        {
            return false;
        }
        let front_removed = self
            .dialogs
            .current_dialog()
            .is_some_and(|dialog| dialog.view_id == view_id);
        self.dialogs
            .dialogs
            .retain(|dialog| dialog.view_id != view_id);
        if front_removed {
            self.restore_focus_after_modal_change(None);
        }
        true
    }

    /// Mirror the system clipboard into the engine so page reads, pastes and
    /// `navigator.clipboard.readText()` see changes made outside Solene.
    pub(crate) fn sync_clipboard_from_system(&mut self, tx: &mut Tx) {
        tx.read_clipboard(crate::shell::on_clipboard(
            move |s: &mut State, content: &ClipboardContent, _tx: &mut Tx| {
                let text = content.text().to_string();
                let request_id = s.next_request();
                s.send_untracked(EngineCommand::SetClipboardText { request_id, text });
            },
        ));
    }

    pub(crate) fn flush_basics_side_effects(&mut self, tx: &mut Tx) {
        if !self.dialogs.clipboard_writes.is_empty() {
            let text = self.dialogs.clipboard_writes.pop_back().unwrap_or_default();
            self.dialogs.clipboard_writes.clear();
            tx.copy(text);
        }
    }

    pub(crate) fn current_dialog_input_mut(&mut self) -> &mut TextEdit {
        if let Some(dialog) = self.dialogs.dialogs.front_mut() {
            return &mut dialog.input;
        }
        // The dialog can be pruned by Crashed/ViewClosed before the next view
        // rebuild; an already-queued edit event must not panic.
        self.dialogs.stale_dialog_input = TextEdit::default();
        &mut self.dialogs.stale_dialog_input
    }

    pub(crate) fn accept_current_dialog(&mut self, tx: &mut Tx) {
        self.answer_current_dialog(true, tx);
    }

    pub(crate) fn cancel_current_dialog(&mut self, tx: &mut Tx) {
        self.answer_current_dialog(false, tx);
    }

    pub(crate) fn dismiss_current_dialog(&mut self, tx: &mut Tx) {
        let accept = self
            .dialogs
            .current_dialog()
            .is_some_and(|dialog| dialog.kind == DialogKind::Alert);
        self.answer_current_dialog(accept, tx);
    }

    fn answer_current_dialog(&mut self, accept: bool, tx: &mut Tx) {
        let Some(dialog) = self.dialogs.dialogs.pop_front() else {
            return;
        };
        let accept = match dialog.kind {
            DialogKind::Alert => true,
            _ => accept,
        };
        let text = match dialog.kind {
            DialogKind::Prompt if accept => Some(dialog.input.text.clone()),
            _ => None,
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerDialog {
            request_id,
            dialog_id: dialog.dialog_id,
            accept,
            text,
        });
        self.restore_focus_after_modal_change(Some(tx));
    }
}

pub(crate) fn sanitize_and_format_site(raw: &str) -> String {
    const MAX_SITE_CHARS: usize = 44;
    let cleaned: String = raw
        .chars()
        .filter(|&ch| {
            !ch.is_control()
                && !matches!(
                    ch,
                    '\u{061C}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{202A}'..='\u{202E}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return "Unknown site".to_string();
    }
    let has_non_ascii = !trimmed.is_ascii();
    let has_punycode = trimmed
        .split('.')
        .any(|label| label.to_ascii_lowercase().starts_with("xn--"));
    let chars: Vec<char> = trimmed.chars().collect();
    let shortened = if chars.len() > MAX_SITE_CHARS {
        // Keep the rightmost characters so the registrable domain is never hidden.
        let tail: String = chars[chars.len() - (MAX_SITE_CHARS - 1)..].iter().collect();
        format!("…{tail}")
    } else {
        trimmed.to_string()
    };
    if has_non_ascii {
        format!("{shortened} [non-ASCII]")
    } else if has_punycode {
        format!("{shortened} [IDN]")
    } else {
        shortened
    }
}

fn prompt_site_for(url: &str) -> String {
    let host = host_of_url(url);
    if !host.is_empty() {
        return sanitize_and_format_site(&host);
    }
    if is_new_tab_url(url) {
        "New Tab".to_string()
    } else if url.starts_with("solene://") {
        "Solene".to_string()
    } else {
        "Unknown site".to_string()
    }
}

fn origin_key_for_url(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        let scheme = scheme.to_ascii_lowercase();
        if matches!(scheme.as_str(), "http" | "https") && !authority.is_empty() {
            return format!("{scheme}://{}", authority.to_ascii_lowercase());
        }
    }
    let host = host_of_url(url);
    if host.is_empty() {
        format!("opaque:{}", url.trim().to_ascii_lowercase())
    } else {
        host.to_ascii_lowercase()
    }
}

fn popup_allow_key(origin: &str, private: bool) -> String {
    if private {
        format!("private:{origin}")
    } else {
        origin.to_string()
    }
}

fn strip_nul(value: String) -> String {
    if value.contains('\0') {
        value.chars().filter(|ch| *ch != '\0').collect()
    } else {
        value
    }
}

fn valid_download_path(path: &str) -> bool {
    !path.trim().is_empty()
        && path.starts_with('/')
        && !path.contains('\0')
        && path.len() <= MAX_PICKER_PATH_LEN
}

fn permission_site_for(request: &solene_engine::PermissionRequest, fallback_url: &str) -> String {
    if request.is_file {
        return "Local file".to_string();
    }
    let origin = request.origin.trim();
    if origin.is_empty() || origin.eq_ignore_ascii_case("null") {
        return prompt_site_for(fallback_url);
    }
    if origin.eq_ignore_ascii_case("file") {
        return "Local file".to_string();
    }
    let host = host_of_url(origin);
    if !host.is_empty() {
        return sanitize_and_format_site(&host);
    }
    sanitize_and_format_site(origin)
}

fn authentication_host_for(url: &str, fallback_url: &str) -> String {
    let host = host_of_url(url);
    if !host.is_empty() {
        return sanitize_and_format_site(&host);
    }
    let trimmed = url.trim();
    if !trimmed.is_empty() {
        let rest = trimmed
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(trimmed);
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        if !authority.is_empty() {
            return sanitize_and_format_site(authority);
        }
    }
    prompt_site_for(fallback_url)
}

fn default_picker_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        let path = PathBuf::from(home);
        if path.is_absolute() && path.is_dir() {
            return path;
        }
    }
    PathBuf::from("/")
}

pub(crate) fn list_picker_directory(dir: &Path) -> Result<Vec<FilePickerEntry>, String> {
    let (entries, _) = list_picker_directory_bounded(dir, MAX_PICKER_SCAN_ENTRIES)?;
    Ok(entries)
}

/// List a directory with a hard cap on both entries inspected and metadata
/// calls, so a folder with many files cannot block the UI thread unboundedly.
/// Sorting and the output limit stay the same as the normal picker listing.
pub(crate) fn list_picker_directory_bounded(
    dir: &Path,
    max_scan: usize,
) -> Result<(Vec<FilePickerEntry>, usize), String> {
    let read_dir =
        std::fs::read_dir(dir).map_err(|_| "This folder can't be opened.".to_string())?;
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut inspected = 0usize;
    for entry in read_dir {
        if inspected >= max_scan
            || (dirs.len() >= MAX_PICKER_ENTRIES && files.len() >= MAX_PICKER_ENTRIES)
        {
            break;
        }
        inspected += 1;
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let path = entry.path();
        let Some(path_str) = path.to_str() else {
            continue;
        };
        if path_str.is_empty() || path_str.len() > MAX_PICKER_PATH_LEN || path_str.contains('\0') {
            continue;
        }
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        let is_dir = metadata.is_dir();
        if is_dir {
            if dirs.len() < MAX_PICKER_ENTRIES {
                dirs.push(FilePickerEntry { name, path, is_dir });
            }
        } else if metadata.is_file() && files.len() < MAX_PICKER_ENTRIES {
            files.push(FilePickerEntry { name, path, is_dir });
        }
    }
    let by_name = |a: &FilePickerEntry, b: &FilePickerEntry| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    };
    dirs.sort_by(by_name);
    files.sort_by(by_name);
    let remaining = MAX_PICKER_ENTRIES.saturating_sub(dirs.len());
    dirs.truncate(MAX_PICKER_ENTRIES);
    files.truncate(remaining);
    dirs.extend(files);
    Ok((dirs, inspected))
}

fn navigate_picker_to(state: &mut FilePickerState, path: &Path) -> bool {
    let Some(path_str) = path.to_str() else {
        state.error = Some("That folder name is not valid UTF-8.".to_string());
        return false;
    };
    if path_str.is_empty() || path_str.len() > MAX_PICKER_PATH_LEN || path_str.contains('\0') {
        state.error = Some("That folder path is not valid.".to_string());
        return false;
    }
    let Ok(metadata) = std::fs::metadata(path) else {
        state.error = Some("That folder cannot be opened.".to_string());
        return false;
    };
    if !metadata.is_dir() {
        state.error = Some("That is not a folder.".to_string());
        return false;
    }
    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    match list_picker_directory(&resolved) {
        Ok(entries) => {
            state.dir = resolved;
            state.entries = entries;
            state.selected.clear();
            state.error = None;
            true
        }
        Err(error) => {
            state.error = Some(error);
            false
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

    fn runtime(state: State) -> Runtime<crate::shell::Shell> {
        Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        )
    }

    #[test]
    fn popup_request_accepts_and_opens_a_tab_on_view_created_reply() {
        let (mut state, commands, events) = fake_state();
        let opener_tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(opener_tab, Some(ViewId::new(3)));
        state.mark_user_action();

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
        state.mark_user_action();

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
        assert_eq!(state.dialogs.dialogs.len(), 2);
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
        assert_eq!(rt.state.dialogs.dialogs.len(), 1);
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
        assert!(rt.state.dialogs.dialogs.is_empty());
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
        // An alert comes from a web page, and the start page would take the focus.
        state.browser.tabs[0].navigation.load = LoadState::Loaded;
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
        assert!(rt.state.dialogs.dialogs.is_empty());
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
            state.dialogs.clipboard_writes.back().map(String::as_str),
            Some("copied")
        );
        let mut rt = runtime(state);
        rt.update(|s, tx| s.flush_basics_side_effects(tx));
        assert!(rt.state.dialogs.clipboard_writes.is_empty());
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
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        let reads = rt.take_clipboard_read_requests();
        assert_eq!(reads.len(), 1, "the first poll primes the engine clipboard");
        assert!(rt.complete_clipboard_read(reads[0].id, ClipboardContent::new("initial")));
        rt.frame(0.0);

        rt.update(crate::shell::clipboard);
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
        assert_eq!(state.dialogs.dialog_count(), 1);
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
        assert_eq!(state.dialogs.dialog_count(), 0);
        // An edit event queued before the rebuild must not panic now that the dialog is gone.
        state.current_dialog_input_mut().text = "discarded".to_string();
        assert_eq!(state.dialogs.dialog_count(), 0);
    }

    fn prompt_state(view_id: ViewId) -> (State, CommandLog, EventQueue) {
        let (mut state, commands, events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(tab, Some(view_id));
        state.sync_view_state();
        let _ = take_commands(&commands);
        (state, commands, events)
    }

    fn focused_key(rt: &Runtime<crate::shell::Shell>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key)
    }

    fn camera_permission(
        permission_id: solene_core::PermissionId,
        view_id: ViewId,
    ) -> solene_engine::PermissionRequest {
        solene_engine::PermissionRequest {
            permission_id,
            view_id,
            permission: PermissionKind::Camera,
            kind: PermissionPromptKind::Question,
            is_file: false,
            show_os_hint: false,
            origin: "https://example.com".to_string(),
        }
    }

    #[test]
    fn permission_prompt_names_site_and_answers_safe_allow_once_and_allow_always() {
        for (choice, expected) in [
            ("safe", PermissionOutcome::Block),
            ("allow", PermissionOutcome::AllowOnce),
            ("extra", PermissionOutcome::AllowAlways),
        ] {
            let (mut state, commands, events) = prompt_state(ViewId::new(3));
            queue(
                &events,
                EngineEvent::PermissionRequested(camera_permission(
                    solene_core::PermissionId::new(5),
                    ViewId::new(3),
                )),
            );
            assert!(state.drain_engine());
            let prompt = state.current_prompt().expect("permission prompt");
            assert_eq!(prompt.site, "example.com");
            assert_eq!(prompt.title, "Allow camera access?");
            assert_eq!(prompt.message, "example.com wants to use your camera.");
            assert_eq!(prompt.safe_label, "Block");
            assert_eq!(prompt.allow_label, "Allow once");
            assert_eq!(prompt.extra_label.as_deref(), Some("Allow always"));
            assert!(prompt.modal);
            assert!(take_commands(&commands).is_empty());

            let mut rt = runtime(state);
            rt.poll = Some(crate::shell::poll);
            rt.frame(0.0);
            rt.frame(0.0);
            assert!(rt.find("prompt-card").is_some());
            assert!(rt.find("prompt-safe").is_some());
            assert!(rt.find("prompt-allow").is_some());
            assert!(rt.find("prompt-extra").is_some());
            let tree = rt.accessibility_tree();
            let card = tree
                .nodes
                .iter()
                .find(|(_, node)| node.author_id() == Some("prompt-card"))
                .map(|(_, node)| node)
                .expect("permission prompt card");
            assert!(
                card.label()
                    .is_some_and(|label| label.contains("example.com") && label.contains("camera"))
            );
            assert_eq!(focused_key(&rt).as_deref(), Some("prompt-safe"));

            match choice {
                "safe" => rt.key(KeyEvent {
                    key: Key::Enter,
                    mods: Mods::default(),
                }),
                "allow" => rt.update(|s, tx| s.allow_current_prompt(tx)),
                _ => rt.update(|s, tx| s.allow_always_current_prompt(tx)),
            }
            rt.frame(0.0);
            let sent = take_commands(&commands);
            assert!(
                sent.iter().any(|command| matches!(
                    command,
                    EngineCommand::AnswerPermission {
                        permission_id,
                        outcome,
                        ..
                    } if *permission_id == solene_core::PermissionId::new(5) && *outcome == expected
                )),
                "expected permission outcome {expected:?}, got {sent:?}"
            );
            assert!(rt.state.current_prompt().is_none());
            // A stale second answer cannot be sent after the prompt was erased.
            rt.update(|s, tx| s.allow_current_prompt(tx));
            assert!(
                !take_commands(&commands)
                    .iter()
                    .any(|command| matches!(command, EngineCommand::AnswerPermission { .. }))
            );
        }
    }

    #[test]
    fn system_denied_permission_notice_only_has_a_safe_close_choice() {
        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::PermissionRequested(solene_engine::PermissionRequest {
                permission_id: solene_core::PermissionId::new(6),
                view_id: ViewId::new(3),
                permission: PermissionKind::Microphone,
                kind: PermissionPromptKind::SystemDeniedNotice,
                is_file: false,
                show_os_hint: false,
                origin: "https://example.com".to_string(),
            }),
        );
        assert!(state.drain_engine());
        let prompt = state.current_prompt().expect("permission notice");
        assert_eq!(prompt.site, "example.com");
        assert!(
            prompt
                .message
                .contains("Your system blocks example.com from using your microphone.")
        );
        assert_eq!(prompt.safe_label, "Close");
        assert!(prompt.allow_label.is_empty());
        assert!(prompt.extra_label.is_none());
        let mut rt = runtime(state);
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        rt.frame(0.0);
        assert!(rt.find("prompt-safe").is_some());
        assert!(rt.find("prompt-allow").is_none());
        assert!(rt.find("prompt-extra").is_none());
        assert_eq!(focused_key(&rt).as_deref(), Some("prompt-safe"));
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerPermission {
                permission_id,
                outcome: PermissionOutcome::Dismissed,
                ..
            } if *permission_id == solene_core::PermissionId::new(6)
        )));
        assert!(rt.state.current_prompt().is_none());
    }

    #[test]
    fn permission_cancel_event_and_view_navigation_close_the_prompt_safely() {
        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::PermissionRequested(camera_permission(
                solene_core::PermissionId::new(7),
                ViewId::new(3),
            )),
        );
        assert!(state.drain_engine());
        assert!(state.current_prompt().is_some());
        let _ = take_commands(&commands);
        queue(
            &events,
            EngineEvent::PermissionCancelled {
                permission_id: solene_core::PermissionId::new(7),
                view_id: ViewId::new(3),
            },
        );
        assert!(state.drain_engine());
        assert!(state.current_prompt().is_none());
        assert!(
            take_commands(&commands).is_empty(),
            "a cancelled permission prompt must not be answered again"
        );
        let mut tx = Tx::default();
        state.allow_current_prompt(&mut tx);
        assert!(take_commands(&commands).is_empty());

        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::PermissionRequested(camera_permission(
                solene_core::PermissionId::new(8),
                ViewId::new(3),
            )),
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
            EngineCommand::AnswerPermission {
                permission_id,
                outcome: PermissionOutcome::Cancelled,
                ..
            } if *permission_id == solene_core::PermissionId::new(8)
        )));
    }

    #[test]
    fn authentication_prompt_names_host_focuses_cancel_and_sends_credentials() {
        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::AuthenticationRequested(solene_engine::AuthenticationRequest {
                auth_id: solene_core::AuthId::new(4),
                view_id: ViewId::new(3),
                url: "https://accounts.example/login".to_string(),
                navigates_top_level: true,
            }),
        );
        assert!(state.drain_engine());
        let prompt = state.current_prompt().expect("authentication prompt");
        assert_eq!(prompt.site, "accounts.example");
        assert_eq!(prompt.title, "Sign in to accounts.example");
        assert_eq!(prompt.safe_label, "Cancel");
        assert_eq!(prompt.allow_label, "Sign in");
        assert!(prompt.message.contains("accounts.example"));
        assert!(take_commands(&commands).is_empty());

        let mut rt = runtime(state);
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        rt.frame(0.0);
        for key in [
            "prompt-username",
            "prompt-password",
            "prompt-safe",
            "prompt-allow",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        assert_eq!(focused_key(&rt).as_deref(), Some("prompt-safe"));
        rt.update(|s, _| {
            s.current_auth_username_mut().unwrap().text = "ada".to_string();
            s.current_auth_password_mut().unwrap().text = "s3cret".to_string();
        });
        let debug_prompt = format!("{:?}", rt.state.current_prompt().unwrap());
        assert!(!debug_prompt.contains("s3cret"));
        rt.update(|s, tx| s.allow_current_prompt(tx));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerAuthentication {
                auth_id,
                accept: true,
                username,
                password,
                ..
            } if *auth_id == solene_core::AuthId::new(4)
                && username == "ada"
                && password == "s3cret"
        )));
        assert!(rt.state.current_prompt().is_none());
        assert!(rt.state.dialogs.auth_inputs.is_empty());
        // Do not keep credentials around after the answer.
        assert!(rt.state.current_auth_username().is_none());
    }

    #[test]
    fn authentication_cancel_and_cancel_event_clear_inputs_without_answer() {
        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::AuthenticationRequested(solene_engine::AuthenticationRequest {
                auth_id: solene_core::AuthId::new(5),
                view_id: ViewId::new(3),
                url: "https://accounts.example/login".to_string(),
                navigates_top_level: false,
            }),
        );
        assert!(state.drain_engine());
        state.current_auth_username_mut().unwrap().text = "ada".to_string();
        state.current_auth_password_mut().unwrap().text = "secret".to_string();
        let mut tx = Tx::default();
        state.dismiss_current_prompt(&mut tx);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerAuthentication {
                auth_id,
                accept: false,
                username,
                password,
                ..
            } if *auth_id == solene_core::AuthId::new(5)
                && username.is_empty()
                && password.is_empty()
        )));
        assert!(state.current_prompt().is_none());
        assert!(state.dialogs.auth_inputs.is_empty());

        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::AuthenticationRequested(solene_engine::AuthenticationRequest {
                auth_id: solene_core::AuthId::new(6),
                view_id: ViewId::new(3),
                url: "https://accounts.example/login".to_string(),
                navigates_top_level: false,
            }),
        );
        assert!(state.drain_engine());
        let _ = take_commands(&commands);
        queue(
            &events,
            EngineEvent::AuthenticationCancelled {
                auth_id: solene_core::AuthId::new(6),
                view_id: ViewId::new(3),
            },
        );
        assert!(state.drain_engine());
        assert!(state.current_prompt().is_none());
        assert!(state.dialogs.auth_inputs.is_empty());
        assert!(take_commands(&commands).is_empty());
    }

    #[test]
    fn file_picker_lists_directory_selects_a_file_and_answers_the_chosen_path() {
        let temp = std::env::temp_dir().join(format!(
            "solene-picker-test-{}-{}",
            std::process::id(),
            crate::state::next_test_id()
        ));
        std::fs::create_dir_all(temp.join("adir")).unwrap();
        std::fs::write(temp.join("b.txt"), "hello").unwrap();
        std::fs::write(temp.join("a.png"), "png").unwrap();

        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::FilePickerRequested(solene_engine::FilePickerRequest {
                picker_id: solene_core::FilePickerId::new(7),
                view_id: ViewId::new(3),
                allow_multiple: false,
                accepted_types: "image/*,.png".to_string(),
            }),
        );
        assert!(state.drain_engine());
        let prompt = state.current_prompt().expect("file picker prompt");
        assert_eq!(prompt.site, "example.com");
        assert_eq!(prompt.title, "Choose a file");
        assert_eq!(prompt.safe_label, "Cancel");
        assert_eq!(prompt.allow_label, "Open");
        assert!(state.file_picker_navigate_to(&temp));
        let resolved_dir = state.current_file_picker().unwrap().dir.clone();
        assert_eq!(resolved_dir, std::fs::canonicalize(&temp).unwrap());
        {
            let picker = state.current_file_picker().unwrap();
            assert_eq!(picker.entries.len(), 3);
            assert!(picker.entries[0].is_dir);
            let names: Vec<&str> = picker
                .entries
                .iter()
                .map(|entry| entry.name.as_str())
                .collect();
            assert_eq!(names, ["adir", "a.png", "b.txt"]);
        }
        let chosen = resolved_dir.join("b.txt");
        assert!(state.file_picker_select(&chosen));
        assert_eq!(
            state.current_file_picker().unwrap().selected,
            vec![chosen.to_string_lossy().to_string()]
        );

        let mut rt = runtime(state);
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        rt.frame(0.0);
        for key in [
            "picker-accepted",
            "picker-dir",
            "picker-up",
            "picker-list",
            "picker-entry-0",
            "prompt-safe",
            "prompt-allow",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        assert_eq!(focused_key(&rt).as_deref(), Some("prompt-safe"));
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("image/*") && label.contains(".png"))
        }));
        rt.update(|s, tx| s.allow_current_prompt(tx));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerFilePicker {
                picker_id,
                paths,
                ..
            } if *picker_id == solene_core::FilePickerId::new(7)
                && paths.as_slice() == [chosen.to_string_lossy().to_string()]
        )));
        assert!(rt.state.current_prompt().is_none());
        assert!(rt.state.dialogs.picker_states.is_empty());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn file_picker_multiple_toggles_selection_and_cancel_sends_no_paths() {
        let temp = std::env::temp_dir().join(format!(
            "solene-picker-multi-{}-{}",
            std::process::id(),
            crate::state::next_test_id()
        ));
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(temp.join("one.txt"), "1").unwrap();
        std::fs::write(temp.join("two.txt"), "2").unwrap();

        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::FilePickerRequested(solene_engine::FilePickerRequest {
                picker_id: solene_core::FilePickerId::new(8),
                view_id: ViewId::new(3),
                allow_multiple: true,
                accepted_types: String::new(),
            }),
        );
        assert!(state.drain_engine());
        assert_eq!(state.current_prompt().unwrap().title, "Choose files");
        assert!(state.file_picker_navigate_to(&temp));
        let resolved = state.current_file_picker().unwrap().dir.clone();
        let one = resolved.join("one.txt");
        let two = resolved.join("two.txt");
        assert!(state.file_picker_select(&one));
        assert!(state.file_picker_select(&two));
        assert_eq!(state.current_file_picker().unwrap().selected.len(), 2);
        assert!(state.file_picker_select(&one));
        assert_eq!(
            state.current_file_picker().unwrap().selected,
            vec![two.to_string_lossy().to_string()]
        );

        let mut rt = runtime(state);
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerFilePicker { picker_id, paths, .. }
                if *picker_id == solene_core::FilePickerId::new(8) && paths.is_empty()
        )));
        assert!(rt.state.current_prompt().is_none());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn download_path_prompt_prefills_validates_and_answers() {
        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::DownloadPathRequested {
                path_id: solene_core::DownloadPathId::new(9),
                suggested_path: "/home/user/Downloads/report.pdf".to_string(),
            },
        );
        assert!(state.drain_engine());
        let prompt = state.current_prompt().expect("download path prompt");
        assert_eq!(prompt.site, "Solene");
        assert_eq!(prompt.title, "Save download as");
        assert_eq!(prompt.safe_label, "Cancel");
        assert_eq!(prompt.allow_label, "Save");
        assert_eq!(
            state.current_download_path_input().unwrap().text,
            "/home/user/Downloads/report.pdf"
        );
        assert!(take_commands(&commands).is_empty());

        let mut rt = runtime(state);
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        rt.frame(0.0);
        assert!(rt.find("prompt-path-input").is_some());
        assert!(rt.find("prompt-safe").is_some());
        assert_eq!(focused_key(&rt).as_deref(), Some("prompt-safe"));

        // A relative path keeps the prompt open and shows an error.
        rt.update(|s, _| {
            s.current_download_path_input_mut().unwrap().text = "relative/file.bin".to_string();
        });
        rt.update(|s, tx| s.allow_current_prompt(tx));
        assert!(rt.state.current_prompt().is_some());
        assert!(
            rt.state
                .current_download_path_error()
                .is_some_and(|error| error.contains("absolute"))
        );
        let leftover = take_commands(&commands);
        assert!(
            !leftover
                .iter()
                .any(|command| matches!(command, EngineCommand::AnswerDownloadPath { .. })),
            "invalid path must not be answered: {leftover:?}"
        );
        rt.frame(0.0);
        assert!(rt.find("prompt-path-error").is_some());

        // NUL bytes are rejected too.
        rt.update(|s, _| {
            s.current_download_path_input_mut().unwrap().text = "/tmp/bad\0name".to_string();
        });
        rt.update(|s, tx| s.allow_current_prompt(tx));
        assert!(rt.state.current_prompt().is_some());
        assert!(
            rt.state
                .current_download_path_error()
                .is_some_and(|error| error.contains("NUL"))
        );

        rt.update(|s, _| {
            s.current_download_path_input_mut().unwrap().text = "/tmp/solene-save.bin".to_string();
        });
        rt.update(|s, tx| s.allow_current_prompt(tx));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerDownloadPath {
                path_id,
                path: Some(path),
                ..
            } if *path_id == solene_core::DownloadPathId::new(9) && path == "/tmp/solene-save.bin"
        )));
        assert!(rt.state.current_prompt().is_none());
        assert!(rt.state.dialogs.path_inputs.is_empty());

        // Cancel answers with None.
        let (mut state, commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::DownloadPathRequested {
                path_id: solene_core::DownloadPathId::new(10),
                suggested_path: "/tmp/other.bin".to_string(),
            },
        );
        assert!(state.drain_engine());
        let mut tx = Tx::default();
        state.dismiss_current_prompt(&mut tx);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerDownloadPath {
                path_id,
                path: None,
                ..
            } if *path_id == solene_core::DownloadPathId::new(10)
        )));
        assert!(state.current_prompt().is_none());
    }

    #[test]
    fn download_path_prompt_is_app_level_and_duplicate_requests_are_ignored() {
        let (mut state, _commands, events) = prompt_state(ViewId::new(3));
        queue(
            &events,
            EngineEvent::DownloadPathRequested {
                path_id: solene_core::DownloadPathId::new(11),
                suggested_path: "/tmp/one.bin".to_string(),
            },
        );
        assert!(state.drain_engine());
        assert!(!state.on_download_path_requested(
            solene_core::DownloadPathId::new(11),
            "/tmp/duplicate.bin".to_string()
        ));
        assert_eq!(
            state.current_download_path_input().unwrap().text,
            "/tmp/one.bin"
        );
        // Navigating or closing a tab does not prune the app-level path prompt.
        queue(
            &events,
            EngineEvent::LoadStarted {
                view_id: ViewId::new(3),
                url: "https://other.example/".to_string(),
            },
        );
        assert!(state.drain_engine());
        assert!(state.current_prompt().is_some());
        state.close_tab(state.browser.active_tab_id().unwrap());
        assert!(state.current_prompt().is_some());
    }

    #[test]
    fn prompt_site_formatting_preserves_tail_strips_bidi_and_flags_idn() {
        let long = "accounts.google.com.verify.session.aaaaaaaaaaaaaaaaaaaa.evil.example";
        let formatted = sanitize_and_format_site(long);
        assert!(formatted.starts_with('…'));
        assert!(formatted.ends_with(".evil.example"));

        let bidi = "bank\u{202E}moc.live\u{202C}.example";
        let cleaned = sanitize_and_format_site(bidi);
        assert!(!cleaned.contains('\u{202E}'));
        assert!(!cleaned.contains('\u{202C}'));

        let puny = sanitize_and_format_site("xn--pple-43d.com");
        assert!(puny.contains("[IDN]"));

        let non_ascii = sanitize_and_format_site("p\u{0430}ypal.com");
        assert!(non_ascii.contains("[non-ASCII]"));
    }

    #[test]
    fn subresource_authentication_prompt_warns_about_embedded_frame() {
        let (mut state, _commands, events) = prompt_state(ViewId::new(3));
        let tab_id = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab_id) {
            tab.url = "https://top.example/article".to_string();
        }
        queue(
            &events,
            EngineEvent::AuthenticationRequested(solene_engine::AuthenticationRequest {
                auth_id: solene_core::AuthId::new(7),
                view_id: ViewId::new(3),
                url: "https://tracker.evil/secret".to_string(),
                navigates_top_level: false,
            }),
        );
        assert!(state.drain_engine());
        let prompt = state.current_prompt().expect("auth prompt");
        assert!(prompt.message.contains("embedded frame"));
        assert!(prompt.message.contains("top.example"));
        assert!(prompt.message.contains("tracker.evil"));
    }

    #[test]
    fn js_dialog_displays_visible_site_attribution_and_file_reader_caps_special_files() {
        let (mut state, _commands, events) = prompt_state(ViewId::new(3));
        let tab_id = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab_id) {
            tab.url = "https://shop.example/checkout".to_string();
        }
        queue(
            &events,
            EngineEvent::DialogRequested {
                dialog_id: RequestId::new(4),
                view_id: ViewId::new(3),
                kind: solene_engine::DialogKind::Alert,
                message: "Confirm payment".to_string(),
                default_text: String::new(),
            },
        );
        assert!(state.drain_engine());
        let mut rt = rune::Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            rune::Env::new(true, 1.0),
        );
        rt.frame(0.0);
        assert!(rt.find("dialog-site").is_some());

        // Special files like /dev/zero must be rejected immediately.
        let err = read_regular_file_limited(Path::new("/dev/zero"), 1024).unwrap_err();
        assert!(err.contains("regular file"));
    }
}
