//! Commands that only change one thing or return a small fixed answer.

use super::*;
use crate::{
    ConnectionInfo, ConnectionState, HistoryStep, Indicators, PermissionKind, PermissionSetting,
    ProcessInfo, SiteData, SiteInfo, SitePermission,
};

/// A 1×1 gray PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 0x3a, 0x7e, 0x9b, 0x55, 0, 0, 0, 0x0a, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9c, 0x63, 0x68, 0, 0, 0, 0x82, 0, 0x81, 0x77, 0xcd, 0x72, 0xb6, 0, 0, 0, 0, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

pub(super) fn run(state: &mut MockState, command: EngineCommand) {
    let Some(request_id) = command.request_id() else {
        return;
    };
    if let Some(view_id) = command.view_id()
        && !state.views.contains_key(&view_id)
    {
        enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
        return;
    }
    enqueue_reply(state, request_id, Ok(EngineReply::Empty));
    let event = match command {
        EngineCommand::HardReload { view_id, .. } => {
            if let Some(url) = state.views.get(&view_id).map(|view| view.url.clone()) {
                start_load(state, view_id, url, false);
            }
            return;
        }
        EngineCommand::SetZoom { view_id, zoom, .. } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                view.zoom = zoom;
            }
            EngineEvent::ZoomChanged { view_id, zoom }
        }
        EngineCommand::SetMuted { view_id, muted, .. } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                view.muted = muted;
            }
            EngineEvent::IndicatorsChanged {
                view_id,
                indicators: Indicators {
                    muted,
                    ..Indicators::default()
                },
            }
        }
        EngineCommand::ExitFullscreen { view_id, .. } => EngineEvent::FullscreenChanged {
            view_id,
            fullscreen: false,
        },
        EngineCommand::Screenshot { view_id, .. } => EngineEvent::ScreenshotReady {
            request_id,
            view_id,
            width: 1,
            height: 1,
            png: PNG.to_vec(),
        },
        EngineCommand::Thumbnail {
            view_id,
            width,
            height,
            ..
        } => EngineEvent::ThumbnailReady {
            request_id,
            view_id,
            width,
            height,
            rgba: [0x80, 0x90, 0xa0, 0xff].repeat(width as usize * height as usize),
        },
        EngineCommand::GetPageSource { view_id, .. } => EngineEvent::PageSource {
            request_id,
            view_id,
            url: state.views[&view_id].url.clone(),
            source: "<!doctype html>\n<title>Mock page</title>\n<p>Hello</p>\n".into(),
        },
        EngineCommand::RunScript { view_id, .. } => EngineEvent::ScriptResult {
            request_id,
            view_id,
            json: Some("null".into()),
            error: String::new(),
        },
        EngineCommand::GetViewHistory { view_id, .. } => {
            let view = &state.views[&view_id];
            EngineEvent::ViewHistory {
                request_id,
                view_id,
                position: view.history_index as u32,
                entries: view
                    .history
                    .iter()
                    .map(|url| HistoryStep {
                        url: url.clone(),
                        title: title_for_url(url),
                    })
                    .collect(),
            }
        }
        EngineCommand::SnapshotView { view_id, .. } => EngineEvent::ViewSnapshot {
            request_id,
            view_id,
            state: state.views[&view_id].history.join("\n").into_bytes(),
        },
        EngineCommand::GetSiteInfo { view_id, .. } => {
            let secure = state.views[&view_id].url.starts_with("https:");
            EngineEvent::SiteInfoResult {
                request_id,
                view_id,
                info: SiteInfo {
                    connection: ConnectionInfo {
                        state: if secure {
                            ConnectionState::Secure
                        } else {
                            ConnectionState::NotSecure
                        },
                        protocol: if secure { "TLS 1.3" } else { "" }.into(),
                        issuer: if secure { "Mock Authority" } else { "" }.into(),
                        ..ConnectionInfo::default()
                    },
                    permissions: [
                        PermissionKind::Camera,
                        PermissionKind::Microphone,
                        PermissionKind::Geolocation,
                        PermissionKind::Notifications,
                    ]
                    .map(|permission| SitePermission {
                        permission,
                        setting: PermissionSetting::Ask,
                    })
                    .to_vec(),
                    cookies: 3,
                    stored_bytes: 48_000,
                },
            }
        }
        EngineCommand::ListSiteData { .. } => EngineEvent::SiteDataResult {
            request_id,
            sites: vec![SiteData {
                site: "example.org".into(),
                cookies: 3,
                stored_bytes: 48_000,
            }],
        },
        EngineCommand::Fetch { .. } | EngineCommand::FetchFile { .. } => EngineEvent::Fetched {
            request_id,
            status: 0,
            bytes: Vec::new(),
            error: "The mock engine has no network.".into(),
        },
        EngineCommand::GetProcesses { .. } => EngineEvent::Processes {
            request_id,
            processes: vec![ProcessInfo {
                pid: std::process::id(),
                kind: "Browser".into(),
                title: "Solene".into(),
                memory_bytes: 120 << 20,
                cpu_percent: 0.4,
                views: Vec::new(),
            }],
        },
        EngineCommand::SetDevTools { enabled, .. } => EngineEvent::DevTools {
            request_id,
            enabled,
            port: 6000,
        },
        _ => return,
    };
    let view = event.view_id();
    enqueue(state, Instant::now(), view, event);
}
