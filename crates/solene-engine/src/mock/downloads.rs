//! Downloads that finish by themselves.

use super::*;

pub(super) fn run(state: &mut MockState, command: EngineCommand) {
    match command {
        EngineCommand::DownloadUrl {
            request_id,
            view_id,
            url,
            ..
        } => {
            if !state.views.contains_key(&view_id) {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            } else {
                let download_id = state.next_download_id;
                state.next_download_id += 1;
                let private = state.views.get(&view_id).is_some_and(|view| view.private);
                let entry = DownloadEntry {
                    id: download_id,
                    url,
                    destination: format!("/tmp/solene-download-{download_id}"),
                    status: DownloadStatus::Completed,
                    is_private: private,
                    downloaded_size: 1024,
                    total_size: Some(1024),
                    can_resume: false,
                    can_retry: false,
                    waiting_to_retry: false,
                    bytes_per_second: 0,
                    error: None,
                };
                state.downloads.push(entry.clone());
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    None,
                    EngineEvent::DownloadChanged {
                        change: DownloadChange::Added,
                        download: entry,
                    },
                );
            }
        }
        EngineCommand::DownloadAction {
            request_id,
            download_id,
            action,
        } => {
            use crate::DownloadAction;
            if let Some(download) = state.downloads.iter_mut().find(|d| d.id == download_id) {
                let mut removed = false;
                match action {
                    DownloadAction::Cancel => {
                        download.status = DownloadStatus::Canceled;
                    }
                    DownloadAction::Pause => download.status = DownloadStatus::Paused,
                    DownloadAction::Resume => download.status = DownloadStatus::InProgress,
                    DownloadAction::Retry => download.status = DownloadStatus::InProgress,
                    DownloadAction::Remove => {
                        removed = true;
                    }
                }
                let entry = download.clone();
                if removed {
                    state.downloads.retain(|d| d.id != download_id);
                }
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    None,
                    EngineEvent::DownloadChanged {
                        change: if removed {
                            DownloadChange::Removed
                        } else {
                            DownloadChange::Updated
                        },
                        download: entry,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            }
        }
        EngineCommand::SyncDownloads { request_id } => {
            enqueue_reply(state, request_id, Ok(EngineReply::Empty));
            for download in state.downloads.clone() {
                enqueue(
                    state,
                    Instant::now(),
                    None,
                    EngineEvent::DownloadChanged {
                        change: DownloadChange::Updated,
                        download,
                    },
                );
            }
        }
        _ => unreachable!("not a command of this module"),
    }
}
