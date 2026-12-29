//! What an address does: the fake loads and the history of a view.

use super::*;

pub(super) fn normalize_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "solene://newtab".to_string()
    } else {
        trimmed.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadKind {
    NewTab,
    Normal,
    Slow,
    Error,
    Crash,
    Popup,
}

pub(super) fn classify_url(url: &str) -> LoadKind {
    let lower = url.to_ascii_lowercase();
    let path = lower.split(['?', '#']).next().unwrap_or(lower.as_str());
    let path = path.trim_end_matches('/');
    if lower.is_empty() || path == "solene://newtab" {
        LoadKind::NewTab
    } else if path == "solene://crash" {
        LoadKind::Crash
    } else if path == "solene://slow" || path.starts_with("solene://slow/") {
        LoadKind::Slow
    } else if path == "solene://popup" || path.starts_with("solene://popup/") {
        LoadKind::Popup
    } else if path == "solene://error" || lower.contains("error") {
        LoadKind::Error
    } else {
        LoadKind::Normal
    }
}

pub(super) fn host_of_url(url: &str) -> Option<&str> {
    let authority_start = url.find("://").map_or(0, |index| index + 3);
    let rest = &url[authority_start..];
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        stripped.split(']').next()?
    } else {
        authority.split(':').next()?
    };
    if host.is_empty() { None } else { Some(host) }
}

pub(super) fn title_for_url(url: &str) -> String {
    if let Some(host) = host_of_url(url) {
        if host.eq_ignore_ascii_case("example.com") || host.eq_ignore_ascii_case("www.example.com")
        {
            return "Example Domain".to_string();
        }
        return host.to_string();
    }
    url.to_string()
}

/// Moves `delta` entries through the history. A step past either end stays put.
pub(super) fn traverse(state: &mut MockState, request_id: RequestId, view_id: ViewId, delta: i32) {
    let Some(view) = state.views.get_mut(&view_id) else {
        enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
        return;
    };
    let target = view
        .history_index
        .checked_add_signed(delta as isize)
        .filter(|index| *index != view.history_index && *index < view.history.len());
    let url = target.map(|index| {
        view.history_index = index;
        view.history[index].clone()
    });
    enqueue_reply(state, request_id, Ok(EngineReply::Empty));
    if let Some(url) = url {
        start_load(state, view_id, url, false);
    } else {
        enqueue_history(state, view_id, Instant::now());
    }
}

pub(super) fn enqueue_history(state: &mut MockState, view_id: ViewId, at: Instant) {
    let Some(view) = state.views.get(&view_id) else {
        return;
    };
    let event = EngineEvent::HistoryChanged {
        view_id,
        can_go_back: view.history_index > 0,
        can_go_forward: view.history_index + 1 < view.history.len(),
        position: view.history_index as u32,
        length: view.history.len() as u32,
    };
    enqueue(state, at, Some(view_id), event);
}

pub(super) fn start_load(state: &mut MockState, view_id: ViewId, url: String, push_history: bool) {
    let timing = state.timing;
    let Some(view) = state.views.get_mut(&view_id) else {
        return;
    };
    if push_history && view.history.get(view.history_index) != Some(&url) {
        view.history.truncate(view.history_index + 1);
        view.history.push(url.clone());
        view.history_index = view.history.len() - 1;
    }
    view.url = url.clone();
    let viewport = view.viewport;
    let private = view.private;
    if !private && !url.starts_with("solene://") {
        let title = title_for_url(&url);
        if let Some(entry) = state.history.iter_mut().find(|entry| entry.url == url) {
            entry.visit_count += 1;
            if !title.is_empty() {
                entry.title = title;
            }
            entry.last_visited_unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
        } else {
            state.history.push(HistoryEntry {
                url: url.clone(),
                title,
                visit_count: 1,
                last_visited_unix: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0),
            });
        }
    }

    state.queue.retain(|queued| queued.view != Some(view_id));
    let kind = classify_url(&url);
    let now = Instant::now();

    if kind == LoadKind::NewTab {
        enqueue(
            state,
            now,
            Some(view_id),
            EngineEvent::UrlChanged {
                view_id,
                url: url.clone(),
            },
        );
        enqueue_history(state, view_id, now);
        enqueue(
            state,
            now,
            Some(view_id),
            EngineEvent::TitleChanged {
                view_id,
                title: "New Tab".to_string(),
            },
        );
        enqueue(
            state,
            now,
            Some(view_id),
            EngineEvent::LoadFinished { view_id, url },
        );
        return;
    }

    let step = match kind {
        LoadKind::Slow => timing.slow_step,
        _ => timing.step,
    };
    let at = |slots: u32| now + step.saturating_mul(slots);

    enqueue(
        state,
        now,
        Some(view_id),
        EngineEvent::LoadStarted {
            view_id,
            url: url.clone(),
        },
    );
    enqueue(
        state,
        now,
        Some(view_id),
        EngineEvent::UrlChanged {
            view_id,
            url: url.clone(),
        },
    );
    enqueue_history(state, view_id, now);
    for (slots, progress) in [(1, 0.3_f32), (2, 0.6_f32), (3, 0.85_f32)] {
        enqueue(
            state,
            at(slots),
            Some(view_id),
            EngineEvent::LoadProgress { view_id, progress },
        );
    }

    match kind {
        LoadKind::Error => {
            let message = format!("Mock load failed: simulated network error while loading {url}");
            enqueue(
                state,
                at(4),
                Some(view_id),
                EngineEvent::LoadFailed {
                    view_id,
                    url,
                    message,
                },
            );
        }
        LoadKind::Crash => {
            enqueue(
                state,
                at(4),
                Some(view_id),
                EngineEvent::Crashed {
                    view_id,
                    reason: "Mock renderer process crashed".to_string(),
                },
            );
        }
        _ => {
            let title = title_for_url(&url);
            enqueue(
                state,
                at(3),
                Some(view_id),
                EngineEvent::TitleChanged { view_id, title },
            );
            let frame_id = FrameId::new(state.next_frame_id);
            state.next_frame_id += 1;
            let frame = make_cpu_frame(view_id, frame_id, viewport);
            enqueue(
                state,
                at(4),
                Some(view_id),
                EngineEvent::FrameReady {
                    view_id,
                    frame_id,
                    frame: FrameData::Cpu(frame),
                },
            );
            if kind == LoadKind::Popup {
                let popup_id = RequestId::new(state.next_popup_id);
                state.next_popup_id += 1;
                enqueue(
                    state,
                    at(4),
                    Some(view_id),
                    EngineEvent::PopupRequested {
                        popup_id,
                        opener: Some(view_id),
                        url: POPUP_URL.to_string(),
                        activate: true,
                        is_popup: false,
                        trusted: false,
                    },
                );
            }
            enqueue(
                state,
                at(5),
                Some(view_id),
                EngineEvent::LoadFinished { view_id, url },
            );
        }
    }
}
