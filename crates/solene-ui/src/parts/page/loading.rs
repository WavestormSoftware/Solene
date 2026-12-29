//! The line at the top of a page that loads. It moves only when the engine
//! reports progress, and stays away when a page is there at once.

use std::collections::HashMap;
use std::time::Duration;

use rune::{El, Transition, Tx, el, row};
use solene_core::{LoadState, TabId};

use crate::state::State;
use crate::theme::ThemeTokens;

const WAIT: f64 = 0.2;
/// The full line stays this long before it fades.
const DONE: f64 = 0.25;
const HEIGHT: f32 = 2.0;
/// Shown until the first report, so a slow answer is visible as one.
const START: f32 = 0.08;

#[derive(Default)]
pub(crate) struct Lines(HashMap<TabId, Line>);

struct Line {
    since: f64,
    shown: bool,
    done: Option<f64>,
    part: f32,
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let wake = |tx: &mut Tx, at: f64| tx.wake_after(Duration::from_secs_f64((at - t).max(0.001)));
    let lines = &mut s.parts.page.lines.0;
    lines.retain(|id, _| s.browser.tab(*id).is_some());
    for tab in &s.browser.tabs {
        let progress = match tab.navigation.load {
            LoadState::Loading { progress } => Some(progress),
            _ => None,
        };
        let Some(progress) = progress else {
            let Some(line) = lines.get_mut(&tab.id) else {
                continue;
            };
            if !line.shown {
                lines.remove(&tab.id);
                continue;
            }
            let done = *line.done.get_or_insert_with(|| {
                changed = true;
                line.part = 1.0;
                t
            });
            if t >= done + DONE {
                lines.remove(&tab.id);
                changed = true;
            } else {
                wake(tx, done + DONE);
            }
            continue;
        };
        let line = lines.entry(tab.id).or_insert(Line {
            since: t,
            shown: false,
            done: None,
            part: START,
        });
        if line.done.take().is_some() {
            // A new load while the old line was leaving.
            line.part = START;
            changed = true;
        }
        let part = progress.unwrap_or(0.0).clamp(line.part, 1.0);
        changed |= line.shown && part != line.part;
        line.part = part;
        if !line.shown {
            if t >= line.since + WAIT {
                line.shown = true;
                changed = true;
            } else {
                wake(tx, line.since + WAIT);
            }
        }
    }
    changed
}

pub(super) fn line(s: &State, t: &ThemeTokens, id: TabId) -> Option<El> {
    let line = s.parts.page.lines.0.get(&id).filter(|line| line.shown)?;
    let width = s.page_size(id).unwrap_or(s.viewport).width as f32;
    let paint = el()
        .key("loading-part")
        .h_full()
        .animated_width(width * line.part, t.motion.gentle())
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [(0.0, t.gradient_start), (1.0, t.gradient_end)],
        );
    Some(
        row()
            .key("loading-line")
            .absolute(0.0, 0.0)
            .w_full()
            .h(HEIGHT)
            .role("progressbar")
            .label("Loading the page")
            .range_value(f64::from(line.part * 100.0), 0.0, 100.0)
            .transition(Transition::opacity())
            .transition_motion(t.motion.quick(), t.motion.standard())
            .child(paint),
    )
}

/// For snapshots, which have no time to wait.
pub(super) fn show_now(s: &mut State, id: TabId, part: f32) {
    let line = Line {
        since: 0.0,
        shown: true,
        done: None,
        part,
    };
    s.parts.page.lines.0.insert(id, line);
}
