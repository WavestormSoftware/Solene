//! Ad blocking: which filter lists the engine has, when they are downloaded
//! again, and the sites where nothing is blocked.
//!
//! One download at a time for all windows. The files are read and written on
//! a worker, and pages never wait for them: the engine starts with the rules
//! it compiled last time.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use solene_engine::{BlockList, EngineCommand, EngineEvent};
use solene_services::adblock::{
    self, CATALOGUE, Category, Entry, Request, Response, RuleError, check_rules, default_selection,
    find_list, normalize_site, system_locales,
};
use solene_services::addons::UBLOCK_ORIGIN;
use solene_store::{Area, sites};

use crate::state::State;

const MAX_BYTES: u32 = 32 << 20;
/// Let the first pages have the network.
const FIRST_LOOK: Duration = Duration::from_secs(15);
const LOOK_AGAIN: Duration = Duration::from_secs(30 * 60);
const BETWEEN: Duration = Duration::from_secs(2);
/// Whether uBlock Origin does the work is known by then.
const EXTENSIONS_KNOWN: Duration = Duration::from_secs(3);
/// A download that takes longer is given up.
const TOO_LONG: Duration = Duration::from_secs(180);
/// Without a network a list is tried again after these; then it counts as
/// failed and waits hours.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(20 * 60),
];

/// What the settings ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice {
    level: String,
    /// Extra lists, and those to leave out with a `-` in front.
    lists: Vec<String>,
    custom: Vec<String>,
}

type Lists = Arc<Mutex<Option<adblock::Store>>>;

#[derive(Default)]
pub(super) struct Blocking {
    /// Absent in tests and snapshots: then nothing is read or downloaded.
    dir: Option<PathBuf>,
    lists: Lists,
    applied: Option<Choice>,
    /// Since when it waits to hear which extensions there are.
    asked: Option<Instant>,
    /// Lists the engine got from us.
    given: BTreeSet<String>,
    /// The seat that works on it, and since when.
    busy: Option<(u32, Instant)>,
    downloading: bool,
    /// The settings are applied while a download goes on, by this seat.
    applying: Option<u32>,
    queue: VecDeque<Request>,
    next: Option<Instant>,
    /// The user asked for an update.
    now: bool,
    retries: HashMap<String, (usize, Instant)>,
    entries: Vec<Entry>,
    custom: BTreeMap<String, String>,
    problem: Option<String>,
    my_rules: String,
    sent_rules: Option<String>,
    /// Sites without blocking and without scripts, as the engine knows them.
    off: BTreeSet<String>,
    no_scripts: BTreeSet<String>,
    seen_sites: Option<u64>,
}

impl Blocking {
    pub(super) fn open(&mut self, dir: PathBuf) {
        self.dir = Some(dir);
    }

    /// A window went away. Another one starts over what it was doing.
    pub(super) fn release(&mut self, seat: u32) {
        if self.busy.is_some_and(|(owner, _)| owner == seat) {
            self.stop();
            self.next = Some(Instant::now());
        }
        if self.applying == Some(seat) {
            self.applying = None;
        }
    }

    #[cfg(test)]
    pub(super) fn skip_wait(&mut self) {
        self.next = Some(Instant::now());
    }

    #[cfg(test)]
    pub(super) fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    fn stop(&mut self) {
        self.busy = None;
        self.downloading = false;
    }
}

/// For the settings and the site panel.
#[allow(unused)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Status {
    pub(crate) on: bool,
    /// Every list there is, those that are off too.
    pub(crate) lists: Vec<Entry>,
    /// In the lists that are on.
    pub(crate) rules: usize,
    /// The oldest list that is on, in Unix seconds.
    pub(crate) updated: Option<i64>,
    pub(crate) updating: bool,
    pub(crate) error: Option<String>,
    pub(crate) blocked_today: u64,
    pub(crate) blocked_total: u64,
}

#[allow(unused)]
pub(crate) fn status(s: &State) -> Status {
    let shared = s.parts.privacy.shared.borrow();
    let blocking = &shared.blocking;
    let on = is_on(s);
    let active = || blocking.entries.iter().filter(|entry| on && entry.enabled);
    Status {
        on,
        rules: active().map(|entry| entry.rules).sum(),
        updated: active().filter_map(|entry| entry.updated).min(),
        updating: blocking.downloading || blocking.now,
        error: blocking.problem.clone(),
        blocked_today: s.store.stats().today(),
        blocked_total: s.store.stats().total(),
        lists: blocking.entries.clone(),
    }
}

/// Two blockers do the work twice, and Solene's hides from uBlock Origin what
/// it blocked. So it rests while the other one runs in every window, unless
/// the user changed something about it.
pub(super) fn rests(s: &State) -> bool {
    let untouched = [
        "privacy.adblock",
        "privacy.adblock_lists",
        "privacy.adblock_custom",
    ];
    let mut all = s.extensions.installed.iter();
    untouched.iter().all(|key| s.config.is_default(key))
        && all.any(|one| {
            one.id == UBLOCK_ORIGIN
                && one.enabled
                && one.private_allowed
                && !one.private_refused
                && !one.blocked
                && !one.removed
                && one.load_error.is_none()
        })
}

pub(crate) fn is_on(s: &State) -> bool {
    s.config.text("privacy.adblock") != "off" && !rests(s)
}

/// Turning scripts off for a site is a filter rule too, and so is the repair
/// that is needed beside uBlock Origin.
pub(super) fn is_needed(s: &State) -> bool {
    is_on(s)
        || rests(s)
        || !s
            .parts
            .privacy
            .shared
            .borrow()
            .blocking
            .no_scripts
            .is_empty()
}

// ---------------------------------------------------------------- lists

fn choice(s: &State) -> Choice {
    Choice {
        level: if rests(s) {
            "off".into()
        } else {
            s.config.text("privacy.adblock")
        },
        lists: s.config.list("privacy.adblock_lists"),
        custom: s.config.list("privacy.adblock_custom"),
    }
}

fn catalogue_choice(choice: &Choice, locales: &[&str]) -> BTreeSet<&'static str> {
    if choice.level == "off" {
        return BTreeSet::new();
    }
    let mut on: BTreeSet<_> = default_selection(locales).into_iter().collect();
    if choice.level == "strict" {
        let extra = CATALOGUE
            .iter()
            .filter(|list| list.category == Category::Annoyances);
        on.extend(extra.map(|list| list.id));
    }
    for name in &choice.lists {
        let (name, wanted) = match name.strip_prefix('-') {
            Some(name) => (name, false),
            None => (name.as_str(), true),
        };
        if let Some(list) = find_list(name) {
            if wanted {
                on.insert(list.id);
            } else {
                on.remove(list.id);
            }
        }
    }
    on
}

/// The address behind the id of a list the user added.
pub(super) fn custom_url(s: &State, id: &str) -> Option<String> {
    let shared = s.parts.privacy.shared.borrow();
    shared.blocking.custom.get(id).cloned()
}

/// The new value of `privacy.adblock_lists` after switching one list.
#[allow(unused)]
pub(crate) fn lists_with(s: &State, id: &str, on: bool) -> Vec<String> {
    let mut choice = choice(s);
    choice
        .lists
        .retain(|name| name.strip_prefix('-').unwrap_or(name) != id);
    let locales = system_locales();
    let locales: Vec<&str> = locales.iter().map(String::as_str).collect();
    if catalogue_choice(&choice, &locales).contains(id) != on {
        choice
            .lists
            .push(if on { id.into() } else { format!("-{id}") });
    }
    choice.lists
}

/// What a worker found out, for the UI thread to pass on.
#[derive(Default)]
struct Outcome {
    set: Vec<BlockList>,
    remove: Vec<String>,
    entries: Vec<Entry>,
    /// Addresses of the user's own lists by id.
    custom: Option<BTreeMap<String, String>>,
    my_rules: Option<String>,
    problem: Option<String>,
}

fn read(dir: &std::path::Path, entry: &Entry) -> Option<BlockList> {
    let bytes = std::fs::read(dir.join(format!("{}.txt", entry.id))).ok()?;
    (!bytes.is_empty()).then(|| BlockList {
        id: entry.id.clone(),
        name: entry.name.clone(),
        enabled: true,
        bytes,
    })
}

/// Bring the folder in line with the settings and say what the engine misses.
fn apply(
    lists: &Lists,
    dir: &std::path::Path,
    choice: &Choice,
    given: &BTreeSet<String>,
) -> std::io::Result<Outcome> {
    let locales = system_locales();
    let locales: Vec<&str> = locales.iter().map(String::as_str).collect();
    let mut slot = lists.lock().unwrap_or_else(PoisonError::into_inner);
    let first = slot.is_none();
    if first {
        *slot = Some(adblock::Store::open(dir, &locales)?);
    }
    let Some(store) = slot.as_mut() else {
        return Ok(Outcome::default());
    };
    let mut outcome = Outcome {
        my_rules: first.then(|| store.my_rules().unwrap_or_default()),
        ..Outcome::default()
    };
    if choice.level != "off" {
        let wanted = catalogue_choice(choice, &locales);
        for list in CATALOGUE {
            if store.is_enabled(list.id) != wanted.contains(list.id) {
                store.set_enabled(list.id, wanted.contains(list.id))?;
            }
        }
        for list in store.custom_lists().to_vec() {
            if !choice.custom.iter().any(|url| url.trim() == list.url) {
                store.remove_custom(&list.id)?;
                outcome.remove.push(list.id);
            }
        }
        for url in &choice.custom {
            let known = store
                .custom_lists()
                .iter()
                .any(|list| list.url == url.trim());
            if !known && let Err(error) = store.add_custom(url) {
                outcome.problem = Some(error.to_string());
            }
        }
    }
    outcome.entries = store.entries();
    let custom = store.custom_lists().iter();
    outcome.custom = Some(
        custom
            .map(|list| (list.id.clone(), list.url.clone()))
            .collect(),
    );
    for entry in &outcome.entries {
        let on = entry.enabled && choice.level != "off";
        if on && !given.contains(&entry.id) {
            outcome.set.extend(read(dir, entry));
        } else if !on && (given.contains(&entry.id) || (first && entry.updated.is_some())) {
            // The engine remembers lists between runs, so also those that were
            // turned off while Solene was closed.
            outcome.remove.push(entry.id.clone());
        }
    }
    Ok(outcome)
}

fn pass_on(s: &mut State, outcome: Outcome) {
    {
        let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
        blocking.entries = outcome.entries;
        blocking.problem = outcome.problem;
        if let Some(custom) = outcome.custom {
            blocking.custom = custom;
        }
        if let Some(rules) = outcome.my_rules {
            blocking.my_rules = rules;
        }
        for list in &outcome.set {
            blocking.given.insert(list.id.clone());
        }
        for id in &outcome.remove {
            blocking.given.remove(id);
        }
    }
    for id in outcome.remove {
        s.tell(|request_id| EngineCommand::RemoveBlockList { request_id, id });
    }
    for list in outcome.set {
        let name = list.name.clone();
        s.request(
            |request_id| EngineCommand::SetBlockList { request_id, list },
            move |s, result| {
                if result.is_err() {
                    let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
                    blocking.problem = Some(format!("The engine refused the list {name}."));
                }
            },
        );
    }
    send_rules(s);
}

fn begin(s: &State) {
    let seat = s.parts.privacy.seat.id;
    s.parts.privacy.shared.borrow_mut().blocking.busy = Some((seat, Instant::now()));
}

pub(super) fn sync(s: &mut State) {
    sync_sites(s);
    let now = Instant::now();
    let Some(dir) = s.parts.privacy.shared.borrow().blocking.dir.clone() else {
        return;
    };
    let choice = choice(s);
    let unsure = s.extensions.started && !s.extensions.known;
    let (same, during_download) = {
        let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
        if unsure && now.duration_since(*blocking.asked.get_or_insert(now)) < EXTENSIONS_KNOWN {
            // Loading the lists only to drop them again would cost seconds.
            return;
        }
        if blocking.applying.is_some() {
            return;
        }
        let same = blocking.applied.as_ref() == Some(&choice);
        if let Some((_, since)) = blocking.busy {
            if now.duration_since(since) >= TOO_LONG {
                blocking.stop();
            } else if same || !blocking.downloading {
                return;
            }
        }
        // A slow server must not hold back what the user just changed.
        (same, blocking.busy.is_some())
    };
    if same {
        update(s, now);
        return;
    }
    if during_download {
        let seat = s.parts.privacy.seat.id;
        s.parts.privacy.shared.borrow_mut().blocking.applying = Some(seat);
    } else {
        begin(s);
    }
    let shared = s.parts.privacy.shared.borrow();
    let lists = Arc::clone(&shared.blocking.lists);
    let given = shared.blocking.given.clone();
    drop(shared);
    let wanted = choice.clone();
    s.background(
        move || apply(&lists, &dir, &wanted, &given),
        move |s, result| {
            let missing = {
                let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
                if blocking.applying.take().is_none() {
                    blocking.stop();
                }
                blocking.applied = Some(choice);
                blocking.queue.clear();
                match &result {
                    Ok(outcome) => {
                        let mut on = outcome.entries.iter().filter(|entry| entry.enabled);
                        on.any(|entry| entry.updated.is_none())
                    }
                    Err(_) => false,
                }
            };
            // A list that was never here is worth more than a quiet start.
            let wait = if missing { BETWEEN } else { FIRST_LOOK };
            s.parts.privacy.shared.borrow_mut().blocking.next = Some(Instant::now() + wait);
            match result {
                Ok(outcome) => pass_on(s, outcome),
                Err(error) => file_problem(s, &error),
            }
        },
    );
}

fn file_problem(s: &mut State, error: &std::io::Error) {
    let text = format!("The filter lists can't be saved: {error}.");
    s.parts.privacy.shared.borrow_mut().blocking.problem = Some(text);
}

// ---------------------------------------------------------------- downloads

/// Unix seconds.
fn clock() -> i64 {
    solene_store::now() / 1000
}

/// Whether NetworkManager calls a connection metered, in the answer to
/// `nmcli -t -f GENERAL.METERED device show`.
fn is_metered(answer: &str) -> bool {
    answer
        .lines()
        .filter_map(|line| line.strip_prefix("GENERAL.METERED:"))
        .any(|value| value.trim_start().starts_with("yes"))
}

fn on_metered_network() -> bool {
    if cfg!(test) {
        return false;
    }
    std::process::Command::new("nmcli")
        .env("LC_ALL", "C")
        .args(["-t", "-f", "GENERAL.METERED", "device", "show"])
        .stdin(std::process::Stdio::null())
        .output()
        .is_ok_and(|output| is_metered(&String::from_utf8_lossy(&output.stdout)))
}

/// Download the lists now, also those that are still fresh.
#[allow(unused)]
pub(crate) fn update_now(s: &mut State) {
    if s.private_window || !is_on(s) {
        return;
    }
    let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
    blocking.now = blocking.dir.is_some();
    blocking.next = Some(Instant::now());
}

fn update(s: &mut State, now: Instant) {
    // Private windows use the lists that are there and leave no trace.
    if s.private_window || !is_on(s) {
        return;
    }
    let next = {
        let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
        if blocking.next.is_none_or(|next| now < next) {
            return;
        }
        blocking.queue.pop_front()
    };
    match next {
        Some(request) => fetch(s, request),
        None => look_for_work(s, now),
    }
}

fn look_for_work(s: &mut State, now: Instant) {
    begin(s);
    let shared = s.parts.privacy.shared.borrow();
    let by_user = shared.blocking.now;
    let lists = Arc::clone(&shared.blocking.lists);
    let waiting: BTreeSet<String> = shared
        .blocking
        .retries
        .iter()
        .filter(|(_, (_, at))| *at > now)
        .map(|(id, _)| id.clone())
        .collect();
    drop(shared);
    s.background(
        move || {
            let slot = lists.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(store) = slot.as_ref() else {
                return Vec::new();
            };
            if by_user {
                return store.update_all();
            }
            let mut due = store.due(clock());
            due.retain(|request| !waiting.contains(&request.id));
            if !due.is_empty() && on_metered_network() {
                // The first copy still comes: blocking saves more than it costs.
                let entries = store.entries();
                due.retain(|request| {
                    let mut entries = entries.iter();
                    entries.any(|entry| entry.id == request.id && entry.updated.is_none())
                });
            }
            due
        },
        |s, due| {
            let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
            blocking.stop();
            blocking.now = false;
            let wait = if due.is_empty() {
                let now = Instant::now();
                let retries = blocking.retries.values().map(|(_, at)| *at);
                let soonest = retries.filter(|at| *at > now).min();
                soonest.map_or(LOOK_AGAIN, |at| (at - now).min(LOOK_AGAIN))
            } else {
                blocking.problem = None;
                Duration::ZERO
            };
            blocking.next = Some(Instant::now() + wait);
            blocking.queue = due.into();
        },
    );
}

fn fetch(s: &mut State, request: Request) {
    begin(s);
    s.parts.privacy.shared.borrow_mut().blocking.downloading = true;
    let id = request.id;
    s.query(
        |request_id| EngineCommand::Fetch {
            request_id,
            url: request.url,
            max_bytes: MAX_BYTES,
        },
        move |s, event| match event {
            EngineEvent::Fetched {
                status,
                bytes,
                error,
                ..
            } if error.is_empty() => {
                let response = Response {
                    status: u16::try_from(status).unwrap_or(0),
                    body: bytes,
                    ..Response::default()
                };
                accept(s, id, Some(response));
            }
            _ => no_answer(s, id),
        },
    );
}

/// The network failed, not the list.
fn no_answer(s: &mut State, id: String) {
    let given_up = {
        let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
        let tries = blocking.retries.get(&id).map_or(0, |(tries, _)| *tries);
        match RETRIES.get(tries) {
            Some(wait) => {
                let retry = (tries + 1, Instant::now() + *wait);
                blocking.retries.insert(id.clone(), retry);
                false
            }
            None => {
                blocking.retries.remove(&id);
                true
            }
        }
    };
    if given_up {
        accept(s, id, None);
        return;
    }
    let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
    blocking.stop();
    blocking.problem = Some("The filter lists can't be downloaded. Solene tries again.".into());
    blocking.next = Some(Instant::now() + BETWEEN);
}

/// Check and save an answer, `None` for a list that gave none too often.
fn accept(s: &mut State, id: String, response: Option<Response>) {
    let shared = s.parts.privacy.shared.borrow();
    let lists = Arc::clone(&shared.blocking.lists);
    let dir = shared.blocking.dir.clone().unwrap_or_default();
    drop(shared);
    let list = id.clone();
    let work = move || {
        let mut slot = lists.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(store) = slot.as_mut() else {
            return Ok(Outcome::default());
        };
        let mut outcome = Outcome::default();
        if !store.entries().iter().any(|entry| entry.id == list) {
            // The user removed it while it came in.
            outcome.entries = store.entries();
            return Ok(outcome);
        }
        let changed = match response {
            None => {
                store.failed(&list, clock())?;
                outcome.problem = Some("A filter list can't be reached.".to_string());
                false
            }
            Some(response) => match store.accept(&list, response, clock())? {
                Ok(update) => update == adblock::Update::Changed,
                Err(refusal) => {
                    outcome.problem = Some(refusal.to_string());
                    false
                }
            },
        };
        outcome.entries = store.entries();
        if let Some(entry) = outcome.entries.iter().find(|entry| entry.id == list) {
            if let Some(problem) = &mut outcome.problem {
                *problem = format!("{}: {problem}", entry.name);
            }
            if changed && entry.enabled {
                outcome.set.extend(read(&dir, entry));
            }
        }
        Ok(outcome)
    };
    s.background(work, move |s, result: std::io::Result<Outcome>| {
        let earlier = {
            let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
            blocking.stop();
            blocking.next = Some(Instant::now() + BETWEEN);
            blocking.retries.remove(&id);
            blocking.problem.take()
        };
        match result {
            Ok(mut outcome) => {
                outcome.problem = outcome.problem.or(earlier);
                if !is_on(s) {
                    // Switched off while it came in. It is in the folder now.
                    outcome.set.clear();
                }
                pass_on(s, outcome);
            }
            Err(error) => file_problem(s, &error),
        }
    });
}

// ---------------------------------------------------------------- own rules

/// The user's own rules as typed.
#[allow(unused)]
pub(crate) fn my_rules(s: &State) -> String {
    s.parts.privacy.shared.borrow().blocking.my_rules.clone()
}

/// Save and use the user's own rules. The lines that come back are skipped.
#[allow(unused)]
pub(crate) fn set_my_rules(s: &mut State, text: String) -> Vec<RuleError> {
    let errors = check_rules(&text);
    let lists = {
        let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
        blocking.my_rules.clone_from(&text);
        Arc::clone(&blocking.lists)
    };
    send_rules(s);
    s.background(
        move || {
            let slot = lists.lock().unwrap_or_else(PoisonError::into_inner);
            slot.as_ref()
                .map_or(Ok(Vec::new()), |store| store.set_my_rules(&text))
        },
        |s, saved| {
            if let Err(error) = saved {
                file_problem(s, &error);
            }
        },
    );
    errors
}

/// Google's question about cookies takes no answer while this request fails,
/// and every blocker stops it. An empty reply from the engine itself lets the
/// page go on and tells Google nothing. The question comes before many of
/// Google's pages in Europe.
const REPAIR: &str = "||play.google.com/log?$xmlhttprequest,redirect=nooptext,\
    domain=consent.google.com|consent.youtube.com";

fn rules(blocking: &Blocking, on: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    if on {
        let bad: BTreeSet<usize> = check_rules(&blocking.my_rules)
            .iter()
            .map(|error| error.line)
            .collect();
        let all = blocking.my_rules.lines().zip(1..);
        let good = all.filter(|(line, at)| !bad.contains(at) && !line.trim().is_empty());
        lines.extend(good.map(|(line, _)| line.to_string()));
    }
    for site in &blocking.no_scripts {
        for name in names(site) {
            lines.push(format!("|https://{name}^$csp=script-src 'none'"));
            lines.push(format!("|http://{name}^$csp=script-src 'none'"));
        }
    }
    lines.join("\n")
}

fn send_rules(s: &mut State) {
    let on = is_on(s);
    let repairs = on || rests(s);
    let rules = {
        let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
        let mut rules = rules(blocking, on);
        if repairs {
            rules = format!("{REPAIR}\n{rules}");
        }
        if blocking.sent_rules.as_ref() == Some(&rules) {
            return;
        }
        blocking.sent_rules = Some(rules.clone());
        rules
    };
    s.tell(|request_id| EngineCommand::SetBlockRules { request_id, rules });
}

// ---------------------------------------------------------------- sites

/// The engine wants exact hosts, the user means a site with and without `www`.
fn names(site: &str) -> Vec<String> {
    let mut names = vec![site.to_string()];
    let is_address = site.starts_with('[') || site.parse::<std::net::Ipv4Addr>().is_ok();
    if site.contains('.') && !is_address {
        names.push(format!("www.{site}"));
    }
    names
}

/// One address for all pages of a site, so that http, https and `www` share
/// their switch.
fn key(url: &str) -> Option<String> {
    normalize_site(url).map(|site| format!("https://{site}"))
}

pub(crate) fn blocking_for_site(s: &State, url: &str) -> bool {
    key(url).is_none_or(|key| s.store.sites().get(&key, &sites::AD_BLOCKING_OFF) != Some(true))
}

#[allow(unused)]
pub(crate) fn set_blocking_for_site(s: &mut State, url: &str, on: bool) {
    if let Some(key) = key(url) {
        let off = (!on).then_some(true);
        s.store.sites().set(&key, &sites::AD_BLOCKING_OFF, off);
        sync_sites(s);
    }
}

#[allow(unused)]
pub(crate) fn scripts_for_site(s: &State, url: &str) -> bool {
    key(url).is_none_or(|key| s.store.sites().get(&key, &sites::JAVASCRIPT) != Some(false))
}

/// Turn JavaScript off or on for a site, from its next page. The filter engine
/// does this, so on a site without scripts blocking stays on.
#[allow(unused)]
pub(crate) fn set_scripts_for_site(s: &mut State, url: &str, on: bool) {
    if let Some(key) = key(url) {
        let off = (!on).then_some(false);
        s.store.sites().set(&key, &sites::JAVASCRIPT, off);
        sync_sites(s);
    }
}

/// Pass on what changed in the site settings, whoever changed it.
pub(super) fn sync_sites(s: &mut State) {
    let revision = s.store.changed(Area::Sites);
    if s.parts.privacy.shared.borrow().blocking.seen_sites == Some(revision) {
        return;
    }
    let mut off = BTreeSet::new();
    let mut no_scripts = BTreeSet::new();
    for site in s.store.sites().list() {
        let Some(name) = normalize_site(&site.origin) else {
            continue;
        };
        let values: BTreeMap<_, _> = site.values.into_iter().collect();
        let is = |key: &str, value: &str| values.get(key).is_some_and(|known| known == value);
        if is(sites::AD_BLOCKING_OFF.name(), "true") {
            off.insert(name.clone());
        }
        if is(sites::JAVASCRIPT.name(), "false") {
            no_scripts.insert(name);
        }
    }
    off.retain(|site| !no_scripts.contains(site));
    let changes: Vec<(String, bool)> = {
        let blocking = &mut s.parts.privacy.shared.borrow_mut().blocking;
        blocking.seen_sites = Some(revision);
        blocking.no_scripts = no_scripts;
        let old = std::mem::replace(&mut blocking.off, off);
        old.symmetric_difference(&blocking.off)
            .map(|site| (site.clone(), old.contains(site)))
            .collect()
    };
    for (site, enabled) in changes {
        for site in names(&site) {
            s.tell(|request_id| EngineCommand::SetBlockingForSite {
                request_id,
                site,
                enabled,
            });
        }
    }
    send_rules(s);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(level: &str, lists: &[&str]) -> Choice {
        Choice {
            level: level.into(),
            lists: lists.iter().map(|name| name.to_string()).collect(),
            custom: Vec::new(),
        }
    }

    #[test]
    fn levels_choose_the_lists() {
        let on = |level, lists: &[&str]| catalogue_choice(&choice(level, lists), &["nl_NL"]);
        assert!(on("off", &["easylist"]).is_empty());
        let standard = on("standard", &[]);
        let annoying = |id: &&str| find_list(id).unwrap().category == Category::Annoyances;
        assert!(standard.contains("easylist") && !standard.iter().any(annoying));
        let strict = on("strict", &[]);
        assert!(strict.is_superset(&standard) && strict.iter().any(annoying));
        assert!(!on("strict", &["-easylist"]).contains("easylist"));
        let extra = strict.iter().copied().find(|id| annoying(id)).unwrap();
        assert!(on("standard", &[extra, "no-such-list"]).contains(extra));
        // The engine takes only these characters.
        let valid = |c: char| c.is_ascii_alphanumeric() || c == '-';
        assert!(CATALOGUE.iter().all(|list| list.id.chars().all(valid)));
    }

    #[test]
    fn network_manager_says_what_is_metered() {
        assert!(is_metered(
            "GENERAL.METERED:no\n\nGENERAL.METERED:yes (guessed)\n"
        ));
        assert!(!is_metered(
            "GENERAL.METERED:no (guessed)\nGENERAL.METERED:unknown\n"
        ));
        assert!(!is_metered(""));
    }

    #[test]
    fn rules_for_scripts_are_valid_and_faulty_lines_stay_out() {
        let blocking = Blocking {
            my_rules: "||ads.example^\nexample.com##[\n".into(),
            no_scripts: ["example.org".to_string()].into(),
            ..Blocking::default()
        };
        let text = rules(&blocking, true);
        assert_eq!(check_rules(&text), []);
        assert_eq!(check_rules(REPAIR), []);
        assert!(text.starts_with("||ads.example^\n|https://example.org^$csp="));
        assert_eq!(text.lines().count(), 5);
        assert!(!rules(&blocking, false).contains("ads.example"));
    }
}
