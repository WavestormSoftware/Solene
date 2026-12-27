//! Everyday browser basics state: popups, page dialogs, clipboard sync and errors.
//! Owned by the everyday-basics builder; hooks are called from `state.rs`.

use crate::state::State;
use rune::Tx;
use solene_core::{RequestId, ViewId};
use solene_engine::{DialogKind, EngineReply};

#[derive(Default)]
pub(crate) struct BasicsState {}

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
        _opener: Option<ViewId>,
        _url: String,
        _activate: bool,
        _is_popup: bool,
    ) -> bool {
        let request_id = self.next_request();
        self.send_untracked(solene_engine::EngineCommand::AnswerPopup {
            request_id,
            popup_id,
            accept: false,
        });
        false
    }

    pub(crate) fn on_clipboard_changed(&mut self, _view_id: ViewId, _text: String) -> bool {
        false
    }

    pub(crate) fn on_dialog_requested(
        &mut self,
        _dialog_id: RequestId,
        _view_id: ViewId,
        _kind: DialogKind,
        _message: String,
        _default_text: String,
    ) -> bool {
        false
    }

    pub(crate) fn handle_basics_reply(
        &mut self,
        _request_id: RequestId,
        _reply: Result<EngineReply, solene_engine::EngineError>,
    ) -> Option<bool> {
        None
    }

    pub(crate) fn request_page_copy(&mut self) {}

    pub(crate) fn request_page_cut(&mut self) {}

    pub(crate) fn request_page_paste(&mut self, _tx: &mut Tx) {}

    pub(crate) fn flush_basics_side_effects(&mut self, _tx: &mut Tx) {}
}
