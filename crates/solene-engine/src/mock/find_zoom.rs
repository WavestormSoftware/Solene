//! Find in page and zoom.

use super::*;

pub(super) fn run(state: &mut MockState, command: EngineCommand) {
    match command {
        EngineCommand::FindInPage {
            request_id,
            view_id,
            query,
        } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                view.find_query = query.trim().to_string();
                view.find_match = 0;
                view.find_total = if view.find_query.is_empty() {
                    0
                } else {
                    (view.find_query.chars().count() as u32 % 5) + 1
                };
                let current = view.find_match;
                let total = (view.find_total > 0).then_some(view.find_total);
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::FindInPageResult {
                        view_id,
                        current_match: current,
                        total_matches: total,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::FindNext {
            request_id,
            view_id,
        }
        | EngineCommand::FindPrevious {
            request_id,
            view_id,
        } => {
            let forward = matches!(command, EngineCommand::FindNext { .. });
            if let Some(view) = state.views.get_mut(&view_id) {
                if view.find_total > 0 {
                    view.find_match = if forward {
                        (view.find_match + 1) % view.find_total
                    } else {
                        (view.find_match + view.find_total - 1) % view.find_total
                    };
                }
                let current = view.find_match;
                let total = (view.find_total > 0).then_some(view.find_total);
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::FindInPageResult {
                        view_id,
                        current_match: current,
                        total_matches: total,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::FindEnd {
            request_id,
            view_id,
        } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                view.find_query.clear();
                view.find_match = 0;
                view.find_total = 0;
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::FindInPageResult {
                        view_id,
                        current_match: 0,
                        total_matches: None,
                    },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        EngineCommand::ZoomIn {
            request_id,
            view_id,
        }
        | EngineCommand::ZoomOut {
            request_id,
            view_id,
        }
        | EngineCommand::ZoomReset {
            request_id,
            view_id,
        } => {
            if let Some(view) = state.views.get_mut(&view_id) {
                match command {
                    EngineCommand::ZoomIn { .. } => view.zoom = (view.zoom + 0.1).min(5.0),
                    EngineCommand::ZoomOut { .. } => view.zoom = (view.zoom - 0.1).max(0.25),
                    _ => view.zoom = 1.0,
                }
                let zoom = (view.zoom * 100.0).round() / 100.0;
                enqueue_reply(state, request_id, Ok(EngineReply::Empty));
                enqueue(
                    state,
                    Instant::now(),
                    Some(view_id),
                    EngineEvent::ZoomChanged { view_id, zoom },
                );
            } else {
                enqueue_reply(state, request_id, Err(EngineError::InvalidView(view_id)));
            }
        }
        _ => unreachable!("not a command of this module"),
    }
}
