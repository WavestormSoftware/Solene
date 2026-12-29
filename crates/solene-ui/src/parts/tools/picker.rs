//! Lists, colours and dates that a page lets the browser draw.
//!
//! `PageInfo::picker` holds what the page asked and says that a picker is
//! open. This keeps what you did with it so far.

use rune::{Align, El, Side, Tx};
use solene_core::ViewId;
use solene_engine::{EngineCommand, EngineEvent};

use super::{color, date, select};
use crate::shell::on;
use crate::state::{Picker, State};
use crate::theme::ThemeTokens;
use crate::ui;

/// The one key of every picker, and what has the keyboard while it is open.
pub(super) const KEY: &str = "page-picker";

// Only a few of these exist at a time.
#[allow(clippy::large_enum_variant)]
pub(super) enum Open {
    Select(select::Open),
    Color(color::Open),
    Date(date::Open),
}

pub(super) enum Answer {
    Select(Option<u32>),
    Color(Option<u32>),
    Date(Option<String>),
}

pub(super) fn event(s: &mut State, event: &EngineEvent) -> bool {
    let (view, open) = match event {
        EngineEvent::SelectRequested(request) => (
            request.view_id,
            Open::Select(select::Open::new(&request.items)),
        ),
        EngineEvent::ColorRequested { view_id, color } => {
            (*view_id, Open::Color(color::Open::new(*color)))
        }
        EngineEvent::DateRequested(request) => {
            (request.view_id, Open::Date(date::Open::new(request)))
        }
        EngineEvent::PickerClosed { view_id }
        | EngineEvent::LoadStarted { view_id, .. }
        | EngineEvent::Crashed { view_id, .. }
        | EngineEvent::ViewClosed { view_id } => {
            let had_keyboard = active(s) == Some(*view_id);
            let closed = s.parts.tools.pickers.remove(view_id).is_some();
            if closed && had_keyboard {
                s.parts.tools.moved = true;
                s.parts.tools.focus = Some("page-surface");
            }
            return closed;
        }
        _ => return false,
    };
    let at = s.page_pointer();
    s.parts.tools.pickers.insert(view, (at, open));
    if s.browser.active_tab().and_then(|tab| tab.shown_view()) == Some(view) {
        s.parts.tools.moved = true;
        s.parts.tools.reveal = true;
        s.parts.tools.focus = Some(KEY);
    }
    true
}

/// The view in front, when it has a picker open.
pub(super) fn active(s: &State) -> Option<ViewId> {
    let view = s.browser.active_tab()?.shown_view()?;
    s.page(view)?.picker.as_ref()?;
    s.parts.tools.pickers.contains_key(&view).then_some(view)
}

pub(super) fn open_mut(s: &mut State) -> Option<(ViewId, &mut Open)> {
    let view = active(s)?;
    let (_, open) = s.parts.tools.pickers.get_mut(&view)?;
    Some((view, open))
}

/// Tell the page and close.
pub(super) fn answer(s: &mut State, answer: Answer, tx: &mut Tx) {
    let Some(view_id) = active(s) else { return };
    s.parts.tools.pickers.remove(&view_id);
    s.page_mut(view_id).picker = None;
    s.tell(|request_id| match answer {
        Answer::Select(id) => EngineCommand::AnswerSelect {
            request_id,
            view_id,
            id,
        },
        Answer::Color(color) => EngineCommand::AnswerColor {
            request_id,
            view_id,
            color,
            done: true,
        },
        Answer::Date(value) => EngineCommand::AnswerDate {
            request_id,
            view_id,
            value,
        },
    });
    tx.focus("page-surface", false);
    tx.motion(s.motion().quick());
}

/// Close without a choice.
pub(super) fn cancel(s: &mut State, tx: &mut Tx) {
    let nothing = match open_mut(s) {
        Some((_, Open::Select(_))) => Answer::Select(None),
        Some((_, Open::Color(_))) => Answer::Color(None),
        Some((_, Open::Date(_))) => Answer::Date(None),
        None => return,
    };
    answer(s, nothing, tx);
}

/// A new picker starts with the keyboard and with its choice in sight.
pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    if let Some(key) = s.parts.tools.focus.take() {
        tx.focus_when_shown(key, false);
    }
    if !std::mem::take(&mut s.parts.tools.reveal) {
        return;
    }
    match open_mut(s) {
        Some((_, Open::Select(open))) => open.reveal(tx),
        Some((_, Open::Date(open))) => open.reveal(tx),
        _ => {}
    }
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    let view = active(s)?;
    let (pointer, open) = s.parts.tools.pickers.get(&view)?;
    let [x, y, w, h] = super::area(s);
    // Only a list says where its control is; the others open where you pressed.
    let height = match open {
        Open::Color(_) => color::HEIGHT,
        _ => date::HEIGHT,
    } + 16.0;
    let point = |(px, py): (f32, f32)| {
        let (px, mut py) = (x + px.clamp(0.0, w), y + py.clamp(0.0, h));
        // No room below or above, so cover the spot itself.
        if py < height && py + height > y + h {
            py = (y + h - height).max(0.0);
        }
        [px, py, 1.0, 1.0]
    };
    let (body, at, gap) = match (open, s.page(view)?.picker.as_ref()?) {
        (Open::Select(open), Picker::Select(request)) => {
            let at = [x + request.x, y + request.y, request.min_width, 1.0];
            (open.view(t, request), at, 4.0)
        }
        (Open::Color(open), Picker::Color(_)) => {
            (open.view(t, &s.parts.tools.colors), point(*pointer), 8.0)
        }
        (Open::Date(open), Picker::Date(request)) => (open.view(t, request), point(*pointer), 8.0),
        _ => return None,
    };
    let panel = ui::popover(t, format!("{KEY}-panel"), body);
    // A list can scroll in less room, the others move until they fit.
    let panel = match open {
        Open::Select(_) => panel.anchored_rect_fit(at, Side::Bottom, Align::Start, gap),
        _ => panel.anchored_rect(at, Side::Bottom, Align::Start, gap),
    };
    Some(panel.modal_tx(true, on(cancel)))
}

#[cfg(test)]
mod tests;
