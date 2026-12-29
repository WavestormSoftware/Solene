//! Which view and request an event or command belongs to.

use solene_core::{RequestId, ViewId};

use crate::EngineEvent;

impl EngineEvent {
    pub fn view_id(&self) -> Option<ViewId> {
        use EngineEvent as E;
        match self {
            E::LoadStarted { view_id, .. }
            | E::UrlChanged { view_id, .. }
            | E::TitleChanged { view_id, .. }
            | E::LoadProgress { view_id, .. }
            | E::HistoryChanged { view_id, .. }
            | E::LoadFinished { view_id, .. }
            | E::LoadFailed { view_id, .. }
            | E::FrameReady { view_id, .. }
            | E::Crashed { view_id, .. }
            | E::ViewClosed { view_id }
            | E::CursorChanged { view_id, .. }
            | E::InputMethodStateChanged { view_id, .. }
            | E::ClipboardChanged { view_id, .. }
            | E::DialogRequested { view_id, .. }
            | E::ClipboardReadRequested { view_id, .. }
            | E::FindInPageResult { view_id, .. }
            | E::ZoomChanged { view_id, .. }
            | E::PermissionCancelled { view_id, .. }
            | E::AuthenticationCancelled { view_id, .. } => Some(*view_id),
            E::ContextMenuRequested(request) => Some(request.view_id),
            E::PermissionRequested(request) => Some(request.view_id),
            E::AuthenticationRequested(request) => Some(request.view_id),
            E::FilePickerRequested(request) => Some(request.view_id),
            E::PopupRequested { opener, .. } => *opener,
            _ => None,
        }
    }

    pub fn request_id(&self) -> Option<RequestId> {
        match self {
            EngineEvent::Reply { request_id, .. }
            | EngineEvent::HistoryListResult { request_id, .. }
            | EngineEvent::AutocompleteResults { request_id, .. }
            | EngineEvent::ExtensionsState { request_id, .. } => Some(*request_id),
            _ => None,
        }
    }

    pub fn try_clone(&self) -> Option<Self> {
        Some(match self {
            EngineEvent::DownloadChanged { change, download } => EngineEvent::DownloadChanged {
                change: *change,
                download: download.clone(),
            },
            EngineEvent::ExtensionsChanged { change } => {
                EngineEvent::ExtensionsChanged { change: *change }
            }
            EngineEvent::ShutdownRequested => EngineEvent::ShutdownRequested,
            _ => return None,
        })
    }
}
