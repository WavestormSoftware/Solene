//! uBlock Origin and Bitwarden come with Solene. The signed copies of their
//! store are downloaded once, at the first start with a network, and added
//! without a question. Removing one is final; the extensions page offers it
//! again. Extensions that the user adds from a store are kept up to date in
//! the same way.
//!
//! One window does the work, the one that speaks for the browser. A newer
//! version is kept for the next start, so that nothing stops in the middle of
//! a session.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rune::El;
use solene_engine::{EngineCommand, EngineEvent};
use solene_services::addons::{
    self, Addon, DEFAULTS, Listing, MAX_LISTING_BYTES, MAX_PACKAGE_BYTES, Saved,
};

use crate::icons;
use crate::state::{ExtensionInfo, Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Tone};

const DAY: i64 = 24 * 60 * 60;
const LOOK_AGAIN: Duration = Duration::from_secs(30 * 60);
/// A step that takes longer never answers.
const TOO_LONG: Duration = Duration::from_secs(5 * 60);
/// Without a network it is tried again after these, then every few hours.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(20),
    Duration::from_secs(2 * 60),
    Duration::from_secs(15 * 60),
];
const RARELY: Duration = Duration::from_secs(3 * 60 * 60);
/// An extension that Solene added opens no welcome page for so long.
const QUIET: Duration = Duration::from_secs(15);
/// The engine lists an extension at once, but an older list can be on its way.
const PROOF: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Defaults {
    /// Absent in tests and snapshots: then nothing is downloaded.
    dir: Option<PathBuf>,
    saved: Saved,
    /// Newer versions that came in before this start.
    waiting: BTreeMap<String, String>,
    /// The window that works on one, and since when.
    busy: Option<(u32, Instant, Arc<Addon>)>,
    /// When a failed one is tried again, and how often it was.
    retries: BTreeMap<String, (usize, Instant)>,
    /// Failed in a way that another try in this session can't change.
    refused: BTreeSet<String>,
    next: Option<Instant>,
    added: Vec<String>,
    /// The user pressed the button for these. Whether they come in is seen in
    /// the list of the engine.
    offered: BTreeMap<String, Offered>,
    /// Downloads of packages that were added instead.
    pub(super) taken_downloads: BTreeSet<u64>,
    quiet_until: Option<Instant>,
    /// Said to be installed. The next list of the engine has to show it.
    unproven: Option<Unproven>,
    problem: Option<String>,
}

/// A package that the engine asks the user about.
struct Offered {
    addon: Addon,
    path: PathBuf,
    /// The version that was here before.
    before: Option<String>,
    is_newest: bool,
}

struct Unproven {
    addon: Arc<Addon>,
    /// The version it had before, if it was there.
    before: Option<String>,
    until: Instant,
}

impl Defaults {
    pub(super) fn open(&mut self, dir: PathBuf) {
        self.saved = Saved::load(&dir);
        self.waiting = self.saved.waiting.clone();
        self.dir = Some(dir);
    }

    pub(super) fn is_open(&self) -> bool {
        self.dir.is_some()
    }

    pub(super) fn folder(&self) -> Option<PathBuf> {
        self.dir.clone()
    }

    fn save(&mut self) {
        if let Some(dir) = &self.dir
            && let Err(error) = self.saved.save(dir)
        {
            self.problem = Some(format!("Solene can't save its extensions: {error}"));
        }
    }

    fn is_waiting(&self, addon: &Addon, now: Instant) -> bool {
        self.refused.contains(&addon.id)
            || self.retries.get(&addon.id).is_some_and(|(_, at)| *at > now)
    }

    #[cfg(test)]
    pub(super) fn hurry(&mut self) {
        let now = Instant::now();
        self.next = Some(now);
        self.retries.values_mut().for_each(|(_, at)| *at = now);
        if let Some(unproven) = &mut self.unproven {
            unproven.until = now;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    /// Get it from its store and add it.
    Add,
    /// Add the newer version that is here.
    Update,
    /// Ask whether there is a newer one.
    Look,
}

pub(super) fn with<T>(s: &State, run: impl FnOnce(&mut Defaults) -> T) -> T {
    run(&mut s.parts.extras.extensions.defaults.borrow_mut())
}

/// Who looks after the passwords, told before the engine lists its extensions.
pub(crate) fn at_start(s: &mut State) {
    if let Some(extension_id) = with(s, |defaults| defaults.saved.password_manager.clone()) {
        s.tell(|request_id| EngineCommand::RestorePasswordManager {
            request_id,
            extension_id,
        });
    }
}

fn find<'a>(s: &'a State, addon: &Addon) -> Option<&'a ExtensionInfo> {
    let mut all = s.extensions.installed.iter();
    all.find(|extension| extension.id == addon.id && !extension.removed)
}

pub(crate) fn poll(s: &mut State) {
    let ready = s.extensions.known
        && !s.extensions.frozen_for_scene
        && !s.private_window
        && s.parts.privacy.leads()
        && crate::parts::privacy::is_ready(s)
        && with(s, |defaults| defaults.dir.is_some());
    if !ready {
        return;
    }
    remember_password_manager(s);
    prove(s);
    take_offered(s);
    let now = Instant::now();
    let window = s.window_id;
    let rests = with(s, |defaults| {
        if let Some((owner, since, _)) = &defaults.busy
            && (*owner != window || now.duration_since(*since) >= TOO_LONG)
        {
            defaults.busy = None;
            defaults.unproven = None;
        }
        defaults.busy.is_some() || defaults.next.is_some_and(|next| now < next)
    });
    if rests {
        return;
    }
    let from_stores = with(s, |defaults| {
        let all = defaults.saved.from_stores.values().cloned();
        all.map(Arc::new).collect::<Vec<_>>()
    });
    for addon in DEFAULTS.iter().chain(&from_stores) {
        if let Some(work) = work_for(s, addon, now) {
            with(s, |defaults| {
                defaults.busy = Some((window, Instant::now(), Arc::clone(addon)));
            });
            match work {
                Work::Update => update(s, addon),
                Work::Add | Work::Look => look(s, addon, work),
            }
            return;
        }
    }
    let added = with(s, |defaults| {
        let retries = defaults.retries.values().map(|(_, at)| *at);
        let soonest = retries.filter(|at| *at > now).min();
        let rest = now + LOOK_AGAIN;
        defaults.next = Some(soonest.map_or(rest, |at| at.min(rest)));
        std::mem::take(&mut defaults.added)
    });
    if !added.is_empty() {
        let verb = if added.len() == 1 { "is" } else { "are" };
        let text = format!("{} {verb} ready to use", added.join(" and "));
        s.notify(
            Notice::new(text)
                .icon(&icons::PUZZLE)
                .action("Show", |s, _| s.open_extensions_page()),
        );
    }
}

fn is_default(addon: &Addon) -> bool {
    DEFAULTS.iter().any(|one| one.id == addon.id)
}

fn work_for(s: &State, addon: &Addon, now: Instant) -> Option<Work> {
    let found = find(s, addon).map(|extension| (extension.enabled, extension.version.clone()));
    with(s, |defaults| {
        if defaults.is_waiting(addon, now) {
            return None;
        }
        let comes_along = is_default(addon);
        let given = defaults.saved.given.contains(&addon.id);
        let Some((enabled, version)) = found else {
            return (comes_along && !given).then_some(Work::Add);
        };
        if comes_along && !given {
            // The user had it already.
            defaults.saved.given.insert(addon.id.to_string());
            defaults.save();
        }
        if !enabled || defaults.saved.held.contains(&addon.id) {
            return None;
        }
        if let Some(newer) = defaults.waiting.remove(&addon.id)
            && addons::is_newer(&newer, &version)
        {
            return Some(Work::Update);
        }
        let checked = defaults.saved.checked.get(&addon.id).copied();
        let clock = solene_store::now() / 1000;
        // A clock that was wrong once must not stop the updates.
        let fresh = checked.is_some_and(|at| (clock - DAY..=clock).contains(&at));
        (!fresh).then_some(Work::Look)
    })
}

/// Over to the next one.
fn done(s: &mut State, addon: &Arc<Addon>) {
    with(s, |defaults| {
        defaults.busy = None;
        defaults.next = None;
        defaults.retries.remove(&addon.id);
        defaults.problem = None;
    });
}

fn failed(s: &mut State, addon: &Arc<Addon>, why: &str) {
    with(s, |defaults| {
        defaults.busy = None;
        defaults.next = None;
        let tries = defaults
            .retries
            .get(&addon.id)
            .map_or(0, |(tries, _)| *tries);
        let wait = RETRIES.get(tries).copied().unwrap_or(RARELY);
        let again = (tries + 1, Instant::now() + wait);
        defaults.retries.insert(addon.id.clone(), again);
        defaults.problem = Some(format!("{} can't be downloaded: {why}.", addon.name));
    });
}

pub(super) fn fetch(
    s: &mut State,
    url: String,
    max_bytes: u32,
    then: impl FnOnce(&mut State, Result<Vec<u8>, String>) + 'static,
) {
    s.query(
        |request_id| EngineCommand::Fetch {
            request_id,
            url,
            max_bytes,
        },
        |s, event| {
            let result = match event {
                EngineEvent::Fetched {
                    status: 200,
                    bytes,
                    error,
                    ..
                } if error.is_empty() => Ok(bytes),
                EngineEvent::Fetched { status, error, .. } if error.is_empty() => {
                    Err(format!("the store answered with error {status}"))
                }
                EngineEvent::Fetched { error, .. } => Err(error),
                _ => Err("the engine can't ask for it".into()),
            };
            then(s, result);
        },
    );
}

fn look(s: &mut State, addon: &Arc<Addon>, work: Work) {
    let one = Arc::clone(addon);
    fetch(
        s,
        addon.listing_url(),
        MAX_LISTING_BYTES,
        move |s, answer| {
            let addon = &one;
            let listing = match answer.and_then(|json| Listing::read(addon, &json)) {
                Ok(listing) => listing,
                Err(why) => return failed(s, addon, &why),
            };
            let here = find(s, addon).map(|extension| extension.version.clone());
            // The user can have a newer one than the store offers to all.
            let is_here = here
                .as_ref()
                .is_some_and(|here| !addons::is_newer(&listing.version, here));
            let is_waiting = with(s, |d| {
                d.saved.waiting.get(&addon.id) == Some(&listing.version)
            }) && here.is_some();
            if is_here || is_waiting {
                checked(s, addon);
                return done(s, addon);
            }
            let url = listing.url.clone();
            let one = Arc::clone(addon);
            fetch(s, url, MAX_PACKAGE_BYTES, move |s, answer| match answer {
                Ok(package) => keep(s, &one, work, listing, package),
                Err(why) => failed(s, &one, &why),
            });
        },
    );
}

fn checked(s: &State, addon: &Addon) {
    with(s, |defaults| {
        let clock = solene_store::now() / 1000;
        defaults.saved.checked.insert(addon.id.to_string(), clock);
        defaults.save();
    });
}

fn keep(s: &mut State, addon: &Arc<Addon>, work: Work, listing: Listing, package: Vec<u8>) {
    let Some(dir) = with(s, |defaults| defaults.dir.clone()) else {
        return;
    };
    let version = listing.version.clone();
    let (one, addon) = (Arc::clone(addon), Arc::clone(addon));
    s.background(
        move || addons::keep_package(&dir, &one, &listing, &package),
        move |s, kept| {
            let addon = &addon;
            let path = match kept {
                Ok(path) => path,
                Err(why) => return failed(s, addon, &why),
            };
            if work == Work::Add {
                return install(s, addon, path);
            }
            with(s, |defaults| {
                let waiting = &mut defaults.saved.waiting;
                waiting.insert(addon.id.to_string(), version);
            });
            checked(s, addon);
            done(s, addon);
        },
    );
}

fn update(s: &mut State, addon: &Arc<Addon>) {
    if let Some(dir) = with(s, |defaults| defaults.dir.clone()) {
        install(s, addon, addons::package_path(&dir, addon));
    }
}

fn install(s: &mut State, addon: &Arc<Addon>, path: PathBuf) {
    // The user can have added it from a file while it came in.
    let before = find(s, addon).map(|extension| extension.version.clone());
    let is_new = before.is_none();
    let Some(text) = path.to_str().map(str::to_string) else {
        return failed(s, addon, "its folder has a name that can't be used");
    };
    if is_new {
        with(s, |d| d.quiet_until = Some(Instant::now() + QUIET));
    }
    let addon = Arc::clone(addon);
    s.request(
        |request_id| EngineCommand::ExtensionInstall {
            request_id,
            path: text,
            unattended: true,
        },
        move |s, result| {
            let addon = &addon;
            // The engine has a copy of its own, or can't use this one.
            let _ = std::fs::remove_file(&path);
            with(s, |defaults| {
                defaults.saved.waiting.remove(&addon.id);
                defaults.save();
            });
            if let Err(error) = result {
                failed(s, addon, "the engine refused it");
                eprintln!("solene: {} can't be added: {error}", addon.name);
                // The same file again would end the same way.
                with(s, |defaults| defaults.refused.insert(addon.id.clone()));
                return;
            }
            with(s, |defaults| {
                defaults.unproven = Some(Unproven {
                    addon: Arc::clone(addon),
                    before,
                    until: Instant::now() + PROOF,
                });
            });
            // Nothing else until the new list is here.
            s.extensions.known = false;
            s.refresh_extensions_now();
        },
    );
}

/// The engine only answers that it tried, so the list decides.
fn prove(s: &mut State) {
    let Some(Unproven {
        addon,
        before,
        until,
    }) = with(s, |defaults| defaults.unproven.take())
    else {
        return;
    };
    let now = find(s, &addon).map(|extension| extension.version.clone());
    if now == before {
        if Instant::now() < until {
            let again = Unproven {
                addon,
                before,
                until,
            };
            with(s, |defaults| defaults.unproven = Some(again));
        } else {
            failed(s, &addon, "it could not be saved");
        }
        return;
    }
    let is_new = before.is_none();
    with(s, |defaults| {
        if is_default(&addon) {
            defaults.saved.given.insert(addon.id.clone());
        }
        if is_new {
            defaults.added.push(addon.name.clone());
        }
    });
    checked(s, &addon);
    if is_new {
        // Without it, private windows would have ads: Solene's own blocker
        // rests while uBlock Origin runs.
        s.extension_set_private_allowed(&addon.id, true);
    }
    done(s, &addon);
}

/// The user agreed to one from a store: from now on it is kept up to date,
/// unless it is an older version.
fn take_offered(s: &State) {
    with(s, |defaults| {
        let new = s.extensions.installed.iter().find(|one| {
            let offered = defaults.offered.get(&one.id);
            // The version from before says nothing about the answer.
            !one.removed
                && offered.is_some_and(|offered| offered.before.as_ref() != Some(&one.version))
        });
        let Some((extension, mut offered)) =
            new.and_then(|one| Some((one, defaults.offered.remove(&one.id)?)))
        else {
            return;
        };
        // The engine has a copy of its own.
        let _ = std::fs::remove_file(offered.path);
        let id = extension.id.clone();
        let saved = &mut defaults.saved;
        if offered.is_newest {
            saved.held.remove(&id);
            offered.addon.name.clone_from(&extension.name);
            if !is_default(&offered.addon) {
                saved.from_stores.insert(id.clone(), offered.addon);
            }
            saved.checked.insert(id, solene_store::now() / 1000);
        } else {
            saved.held.insert(id);
        }
        defaults.save();
    });
}

/// The engine is about to ask the user about this one.
pub(super) fn offer(s: &State, addon: &Addon, path: PathBuf, is_newest: bool) {
    let offered = Offered {
        addon: addon.clone(),
        path,
        before: find(s, addon).map(|extension| extension.version.clone()),
        is_newest,
    };
    with(s, |defaults| {
        defaults.offered.insert(addon.id.clone(), offered);
    });
}

/// The user said no.
pub(crate) fn declined(s: &State) {
    with(s, |defaults| {
        for offered in std::mem::take(&mut defaults.offered).into_values() {
            let _ = std::fs::remove_file(offered.path);
        }
    });
}

/// The user removes an extension. Nothing about it stays behind.
pub(crate) fn forget(s: &State, id: &str) {
    with(s, |defaults| {
        if defaults.saved.held.remove(id) {
            defaults.save();
        }
        let Some(addon) = defaults.saved.from_stores.remove(id) else {
            return;
        };
        defaults.saved.checked.remove(id);
        defaults.waiting.remove(id);
        if defaults.saved.waiting.remove(id).is_some()
            && let Some(dir) = &defaults.dir
        {
            let _ = std::fs::remove_file(addons::package_path(dir, &addon));
        }
        defaults.save();
    });
}

/// The user wants one back.
fn add_again(s: &mut State, addon: &Arc<Addon>) {
    with(s, |defaults| {
        defaults.saved.given.remove(&addon.id);
        defaults.save();
        defaults.refused.remove(&addon.id);
        defaults.retries.remove(&addon.id);
        defaults.problem = None;
        defaults.next = None;
    });
}

/// Whether a tab that an extension opens now is one nobody asked for.
pub(crate) fn is_quiet(s: &State) -> bool {
    with(s, |defaults| {
        defaults
            .quiet_until
            .is_some_and(|until| Instant::now() < until)
    })
}

/// The user turned to an extension: what it opens is asked for.
pub(crate) fn end_quiet(s: &State) {
    with(s, |defaults| defaults.quiet_until = None);
}

fn remember_password_manager(s: &State) {
    let now = &s.extensions.password_manager;
    with(s, |defaults| {
        if defaults.saved.password_manager != *now {
            defaults.saved.password_manager.clone_from(now);
            defaults.save();
        }
    });
}

/// Those that aren't here, for the extensions page.
pub(super) fn missing(s: &State, t: &ThemeTokens) -> Option<El> {
    if s.private_window || !s.extensions.known {
        return None;
    }
    let defaults = s.parts.extras.extensions.defaults.borrow();
    defaults.dir.as_ref()?;
    let rows: Vec<El> = DEFAULTS
        .iter()
        .filter(|addon| find(s, addon).is_none())
        .map(|addon| {
            let busy = defaults.busy.as_ref();
            let busy = busy.is_some_and(|(_, _, one)| one == addon);
            let wanted = !defaults.saved.given.contains(&addon.id);
            let stuck = defaults.retries.contains_key(&addon.id);
            let note = match &defaults.problem {
                Some(problem) if stuck && !busy => problem.as_str(),
                _ => addon.about.as_str(),
            };
            let coming = busy || (wanted && !stuck);
            let label = if coming { "Adding…" } else { "Add" };
            let key = format!("ext-default-{}", addon.name);
            let again = Arc::clone(addon);
            let add = ui::button_if(t, key, label, Tone::Normal, !coming, move |s, _| {
                add_again(s, &again)
            });
            ui::setting_row(t, &addon.name, note, add)
        })
        .collect();
    (!rows.is_empty()).then(|| ui::group(t, rows).key("extensions-defaults"))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{CommandLog, fake_state, take_commands};
    use super::*;
    use solene_core::RequestId;
    use solene_engine::EngineError;
    use solene_services::addons::{BITWARDEN, UBLOCK_ORIGIN};

    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let at = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let name = format!("solene-defaults-{}-{at}", std::process::id());
            Self(std::env::temp_dir().join(name))
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Of "abc".
    const SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn start(dir: &Dir, here: &[(&str, &str)]) -> (State, CommandLog) {
        let (mut s, log, _) = fake_state();
        s.parts.extras.extensions.use_folder(dir.0.clone());
        at_start(&mut s);
        list(&mut s, here);
        (s, log)
    }

    /// The engine tells which extensions there are.
    fn list(s: &mut State, here: &[(&str, &str)]) {
        let all: Vec<_> = here
            .iter()
            .map(|(id, version)| {
                serde_json::json!({"id": id, "name": id, "version": version,
                    "enabled": true, "loaded": true, "private_allowed": true})
            })
            .collect();
        let json = serde_json::json!({ "extensions": all }).to_string();
        assert!(s.apply_extensions_state_json(&json));
    }

    fn tick(s: &mut State) {
        poll(s);
        crate::parts::privacy::finish_jobs(s);
        poll(s);
    }

    fn fetched(log: &CommandLog) -> Option<(RequestId, String)> {
        take_commands(log)
            .into_iter()
            .find_map(|command| match command {
                EngineCommand::Fetch {
                    request_id, url, ..
                } => Some((request_id, url)),
                _ => None,
            })
    }

    fn answer(s: &mut State, request_id: RequestId, bytes: &[u8]) {
        s.handle_engine_event(EngineEvent::Fetched {
            request_id,
            status: 200,
            bytes: bytes.to_vec(),
            error: String::new(),
        });
    }

    fn listing(id: &str, version: &str) -> Vec<u8> {
        let url = "https://addons.mozilla.org/firefox/downloads/file/1/x.xpi";
        serde_json::json!({"guid": id, "current_version": {"version": version,
            "file": {"url": url, "hash": format!("sha256:{SHA}"), "size": 3}}})
        .to_string()
        .into_bytes()
    }

    /// Both downloads of one extension.
    fn download(s: &mut State, log: &CommandLog, id: &str, version: &str) {
        tick(s);
        let (request, url) = fetched(log).expect("asks the store");
        assert!(url.starts_with("https://addons.mozilla.org/api/"), "{url}");
        answer(s, request, &listing(id, version));
        let (request, url) = fetched(log).expect("downloads it");
        assert!(url.ends_with(".xpi"), "{url}");
        answer(s, request, b"abc");
        crate::parts::privacy::finish_jobs(s);
    }

    fn installs(commands: &[EngineCommand]) -> Option<(RequestId, PathBuf)> {
        commands.iter().find_map(|command| match command {
            EngineCommand::ExtensionInstall {
                request_id,
                path,
                unattended: true,
            } => Some((*request_id, path.into())),
            _ => None,
        })
    }

    fn reply(
        s: &mut State,
        request_id: RequestId,
        reply: Result<solene_engine::EngineReply, EngineError>,
    ) {
        s.handle_engine_event(EngineEvent::Reply { request_id, reply });
    }

    #[test]
    fn both_are_added_once_and_a_removed_one_stays_away() {
        let dir = Dir::new();
        let (mut s, log) = start(&dir, &[]);
        let mut here = Vec::new();
        for addon in DEFAULTS.iter() {
            download(&mut s, &log, &addon.id, "1.0");
            let (request, path) = installs(&take_commands(&log)).expect("installs it");
            assert_eq!(std::fs::read(&path).unwrap(), b"abc");
            reply(&mut s, request, Ok(solene_engine::EngineReply::Empty));
            assert!(!path.exists());
            // An answer alone is no proof.
            list(&mut s, &here);
            tick(&mut s);
            assert!(!Saved::load(&dir.0).given.contains(&addon.id));
            here.push((&addon.id, "1.0"));
            list(&mut s, &here);
            poll(&mut s);
            let private = log.lock().unwrap().iter().any(|command| {
                matches!(command, EngineCommand::ExtensionSetPrivateAllowed { extension_id, allowed: true, .. }
                    if *extension_id == addon.id)
            });
            assert!(private);
        }
        tick(&mut s);
        assert_eq!(fetched(&log), None);
        // The welcome page of one stays away until the user turns to it.
        let answers = |s: &mut State| {
            let popup = RequestId::new(900);
            s.on_popup_requested(popup, None, "about:blank".into(), true, false, true);
            take_commands(&log)
                .iter()
                .find_map(|command| match command {
                    EngineCommand::AnswerPopup { accept, .. } => Some(*accept),
                    _ => None,
                })
        };
        assert_eq!(answers(&mut s), Some(false));
        s.extension_click_action(BITWARDEN);
        assert_eq!(answers(&mut s), Some(true));
        let notice = "uBlock Origin and Bitwarden are ready to use";
        assert!(s.notices.iter().any(|one| one.text == notice));

        // The user removes one, now or before the next start.
        let (mut s, log) = start(&dir, &[(BITWARDEN, "1.0")]);
        tick(&mut s);
        assert_eq!(fetched(&log), None);
        add_again(&mut s, &DEFAULTS[0]);
        tick(&mut s);
        assert!(fetched(&log).unwrap().1.contains("ublock-origin"));
    }

    #[test]
    fn a_newer_version_waits_for_the_next_start() {
        let dir = Dir::new();
        let here = [(UBLOCK_ORIGIN, "1.0"), (BITWARDEN, "1.0")];
        // The user had both. A day later there is a newer one.
        let (mut s, log) = start(&dir, &here);
        download(&mut s, &log, UBLOCK_ORIGIN, "2.0");
        assert!(installs(&take_commands(&log)).is_none(), "not now");
        tick(&mut s);
        let (request, _) = fetched(&log).expect("the other one");
        answer(&mut s, request, &listing(BITWARDEN, "1.0"));
        tick(&mut s);
        assert_eq!(fetched(&log), None);

        let (mut s, log) = start(&dir, &here);
        tick(&mut s);
        let commands = take_commands(&log);
        let (request, _) = installs(&commands).expect("the newer one");
        reply(&mut s, request, Ok(solene_engine::EngineReply::Empty));
        list(&mut s, &[(UBLOCK_ORIGIN, "2.0"), (BITWARDEN, "1.0")]);
        poll(&mut s);
        let private = |command: &EngineCommand| {
            matches!(command, EngineCommand::ExtensionSetPrivateAllowed { .. })
        };
        assert!(
            !take_commands(&log).iter().any(private),
            "the user's choice"
        );
    }

    #[test]
    fn an_install_that_did_not_happen_is_tried_again() {
        let dir = Dir::new();
        let here = [(BITWARDEN, "1.0")];
        let (mut s, log) = start(&dir, &here);
        download(&mut s, &log, UBLOCK_ORIGIN, "1.0");
        let (request, _) = installs(&take_commands(&log)).expect("installs it");
        reply(&mut s, request, Ok(solene_engine::EngineReply::Empty));
        list(&mut s, &here);
        with(&s, Defaults::hurry);
        poll(&mut s);
        let given = with(&s, |defaults| defaults.saved.given.contains(UBLOCK_ORIGIN));
        assert!(!given && s.notices.is_empty());
        // The other one is asked about meanwhile.
        let (request, _) = fetched(&log).unwrap();
        answer(&mut s, request, &listing(BITWARDEN, "1.0"));
        with(&s, Defaults::hurry);
        tick(&mut s);
        assert!(fetched(&log).unwrap().1.contains("ublock-origin"));
    }

    #[test]
    fn an_older_version_never_replaces_a_newer_one() {
        let dir = Dir::new();
        let here = [(UBLOCK_ORIGIN, "2.0"), (BITWARDEN, "1.0")];
        let (mut s, log) = start(&dir, &here);
        tick(&mut s);
        let (request, _) = fetched(&log).unwrap();
        answer(&mut s, request, &listing(UBLOCK_ORIGIN, "1.9"));
        tick(&mut s);
        let (_, url) = fetched(&log).unwrap();
        assert!(url.contains("bitwarden"), "{url}");
    }

    #[test]
    fn without_a_network_it_tries_again_and_a_wrong_file_is_never_installed() {
        let dir = Dir::new();
        let (mut s, log) = start(&dir, &[(BITWARDEN, "1.0")]);
        tick(&mut s);
        let (request, _) = fetched(&log).unwrap();
        s.handle_engine_event(EngineEvent::Fetched {
            request_id: request,
            status: 0,
            bytes: Vec::new(),
            error: "no route to host".into(),
        });
        // The other one is asked about meanwhile.
        tick(&mut s);
        let (request, _) = fetched(&log).unwrap();
        answer(&mut s, request, &listing(BITWARDEN, "1.0"));
        tick(&mut s);
        assert_eq!(fetched(&log), None, "not at once");
        with(&s, Defaults::hurry);
        tick(&mut s);
        let (request, _) = fetched(&log).expect("again");
        answer(&mut s, request, &listing(UBLOCK_ORIGIN, "1.0"));
        let (request, _) = fetched(&log).unwrap();
        answer(&mut s, request, b"not it");
        tick(&mut s);
        assert!(installs(&take_commands(&log)).is_none());
        let problem = with(&s, |defaults| defaults.problem.clone()).unwrap();
        assert!(problem.contains("damaged"), "{problem}");
    }

    #[test]
    fn who_looks_after_the_passwords_is_told_at_the_next_start() {
        let dir = Dir::new();
        let (mut s, log) = start(&dir, &[(UBLOCK_ORIGIN, "1.0"), (BITWARDEN, "1.0")]);
        assert!(s.handles_passwords("passwords.save"));
        let json = serde_json::json!({"password_manager": BITWARDEN, "password_saving": false,
            "extensions": [{"id": BITWARDEN, "name": "Bitwarden", "enabled": true}]});
        assert!(s.apply_extensions_state_json(&json.to_string()));
        assert!(!s.handles_passwords("passwords.save"));
        poll(&mut s);
        take_commands(&log);
        let (_, log) = start(&dir, &[]);
        assert!(take_commands(&log).iter().any(|command| matches!(
            command,
            EngineCommand::RestorePasswordManager { extension_id, .. } if extension_id == BITWARDEN
        )));
    }
}
