//! Forget browsing data, in Solene's own files and in the engine.

use std::time::{Duration, Instant};

use solene_engine::{ClearDataOptions, EngineCommand, EngineError, EngineEvent};
use solene_store::{ClearCategory, ClearRange};

use crate::state::State;

/// Closing never takes longer than this because of clearing.
const LIMIT: Duration = Duration::from_millis(if cfg!(test) { 150 } else { 3000 });

/// What people choose to clear. `privacy.clear_on_exit` holds the ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Forget {
    /// Visited pages, closed tabs, and the icons that show where you were.
    History,
    Downloads,
    Cookies,
    Cache,
    /// Zoom, blocking and the other choices per site.
    Sites,
    /// How much was blocked.
    Blocked,
}

impl Forget {
    pub(crate) const ALL: [Self; 6] = [
        Self::History,
        Self::Downloads,
        Self::Cookies,
        Self::Cache,
        Self::Sites,
        Self::Blocked,
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::History => "history",
            Self::Downloads => "downloads",
            Self::Cookies => "cookies",
            Self::Cache => "cache",
            Self::Sites => "sites",
            Self::Blocked => "blocked",
        }
    }

    #[allow(unused)]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::History => "History and closed tabs",
            Self::Downloads => "List of downloads",
            Self::Cookies => "Cookies and site data",
            Self::Cache => "Cached files",
            Self::Sites => "Settings per site",
            Self::Blocked => "Blocked ads counter",
        }
    }

    fn stored(self) -> &'static [ClearCategory] {
        match self {
            Self::History => &[
                ClearCategory::History,
                ClearCategory::Closed,
                ClearCategory::Icons,
            ],
            Self::Downloads => &[ClearCategory::Downloads],
            Self::Cookies | Self::Cache => &[],
            Self::Sites => &[ClearCategory::Sites],
            Self::Blocked => &[ClearCategory::Stats],
        }
    }
}

fn since(range: ClearRange) -> i64 {
    let hours = match range {
        ClearRange::LastHour => 1,
        ClearRange::LastDay => 24,
        ClearRange::LastWeek => 7 * 24,
        ClearRange::LastMonth => 30 * 24,
        ClearRange::All => return 0,
    };
    solene_store::now() / 1000 - hours * 3600
}

/// Clears the store and says what is left for the engine.
fn clear_store(s: &State, what: &[Forget], range: ClearRange) -> Option<ClearDataOptions> {
    let stored: Vec<_> = what
        .iter()
        .flat_map(|part| part.stored())
        .copied()
        .collect();
    if !stored.is_empty() {
        s.store.clear_data(&stored, range);
    }
    let options = ClearDataOptions {
        since_unix: since(range),
        cookies_and_storage: what.contains(&Forget::Cookies),
        cache: what.contains(&Forget::Cache),
        history: what.contains(&Forget::History),
        downloads: what.contains(&Forget::Downloads),
    };
    (options.cookies_and_storage || options.cache || options.history || options.downloads)
        .then_some(options)
}

/// Clear in the store and in the engine, then run `then` with the result.
///
/// Everything follows `range` with two exceptions. The engine's cache in
/// memory is always emptied whole; the one on disk follows the range. The
/// counter of blocked ads knows whole days only. Cookies count by their last
/// use, not by when they were set.
#[allow(unused)]
pub(crate) fn clear_data(
    s: &mut State,
    what: &[Forget],
    range: ClearRange,
    then: impl FnOnce(&mut State, Result<(), EngineError>) + 'static,
) {
    let options = clear_store(s, what, range);
    if what.contains(&Forget::History) {
        s.forget_icons();
    }
    match options {
        Some(options) => s.request(
            |request_id| EngineCommand::ClearData {
                request_id,
                options,
            },
            then,
        ),
        None => then(s, Ok(())),
    }
}

fn chosen(s: &State) -> Vec<Forget> {
    let ids = s.config.list("privacy.clear_on_exit");
    let mut all = Forget::ALL.to_vec();
    all.retain(|part| ids.iter().any(|id| id == part.id()));
    all
}

/// "Clear when Solene closes", also for a run that ended in a crash.
pub(super) fn at_start(s: &mut State) {
    let what = chosen(s);
    if !what.is_empty() && !s.private_window {
        clear_data(s, &what, ClearRange::All, |_, _| {});
    }
}

/// Runs on every way out, while the engine still works. Waits for it, but not
/// for long.
pub(crate) fn on_exit(s: &mut State) {
    let first = !std::mem::replace(&mut s.parts.privacy.shared.borrow_mut().left, true);
    let what = chosen(s);
    // A private profile is deleted as a whole.
    if !first || what.is_empty() || s.private_window {
        return;
    }
    let options = clear_store(s, &what, ClearRange::All);
    s.store.flush();
    let Some(options) = options else { return };
    let request_id = s.next_request();
    let command = EngineCommand::ClearData {
        request_id,
        options,
    };
    if s.engine.send(command).is_err() {
        return;
    }
    let end = Instant::now() + LIMIT;
    while Instant::now() < end {
        let events = s.engine.drain_events(64);
        let answer = |event: &EngineEvent| matches!(event, EngineEvent::Reply { request_id: id, .. } if *id == request_id);
        if events.iter().any(answer) {
            return;
        }
        if events.is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    eprintln!("solene: the engine took too long to clear its data");
}
