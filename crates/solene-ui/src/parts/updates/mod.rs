//! New versions of Solene. Asks GitHub for the signed list of the latest
//! release, and lets `solene-update` check it and put it in place.

use std::cell::{Ref, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use rune::{Cx, El, Tx};
use solene_engine::{EngineCommand, EngineEvent};
use solene_update::{Installed, Release, Version, Way};

use crate::icons;
use crate::parts::toolbar::omnibox::{Place, open_url};
use crate::shell::Shell;
use crate::state::{Notice, SceneEntry, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Tone};

#[cfg(test)]
mod tests;

/// Between two looks without being asked.
const OFTEN: Duration = Duration::from_secs(12 * 60 * 60);
/// The first page comes before the first look.
const AFTER_START: Duration = Duration::from_secs(60);
/// The network may be back then.
const AFTER_FAILURE: Duration = Duration::from_secs(60 * 60);
/// `update.json` and its signature.
const LIST_BYTES: u32 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Phase {
    /// Nobody looked yet.
    #[default]
    Idle,
    Looking,
    Latest,
    /// Released, and not here. Someone has to decide, or it comes another way.
    Released(Release),
    Loading(Version),
    /// In place. It starts after a restart.
    Ready(Version),
    Failed(String),
}

#[derive(Default)]
struct Shared {
    /// `None` in a build that was not released.
    installed: Option<Installed>,
    /// For a download, and for the time of the last look.
    folder: PathBuf,
    phase: Phase,
    /// When to look without being asked.
    next: Option<Instant>,
    /// The version that a notice was about.
    told: Option<Version>,
}

/// One for all windows.
#[derive(Default, Clone)]
pub(crate) struct Ui(Rc<RefCell<Shared>>);

impl Ui {
    /// Without this call nothing looks for updates.
    pub(crate) fn use_computer(&mut self, installed: Installed, folder: PathBuf) {
        let passed = std::fs::metadata(folder.join(LOOKED))
            .and_then(|file| file.modified())
            .ok()
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .unwrap_or(OFTEN);
        let wait = OFTEN.saturating_sub(passed).max(AFTER_START);
        let mut shared = self.0.borrow_mut();
        shared.installed = Some(installed);
        shared.folder = folder;
        shared.next = Some(Instant::now() + wait);
    }

    /// What starts Solene for the desktop. `None` when a package takes care of
    /// that.
    pub(crate) fn launcher(&self) -> Option<PathBuf> {
        match &self.0.borrow().installed {
            Some(installed) => installed.updates_itself().then(|| installed.launcher()),
            None => std::env::current_exe().ok(),
        }
    }

    pub(crate) fn is_ready(&self) -> bool {
        matches!(self.0.borrow().phase, Phase::Ready(_))
    }

    fn phase(&self) -> Ref<'_, Phase> {
        Ref::map(self.0.borrow(), |shared| &shared.phase)
    }

    fn set(&self, phase: Phase) {
        self.0.borrow_mut().phase = phase;
    }

    fn fail(&self, why: String) {
        let mut shared = self.0.borrow_mut();
        shared.phase = Phase::Failed(why);
        shared.next = Some(Instant::now() + AFTER_FAILURE);
    }

    fn is_busy(&self) -> bool {
        matches!(*self.phase(), Phase::Looking | Phase::Loading(_))
    }
}

/// An empty file. Its time is that of the last look.
const LOOKED: &str = "looked";

pub(crate) const SCENES: &[SceneEntry] = &[("update-ready", |s| {
    crate::state::reset_browser(s);
    let tab = s.browser.new_tab("solene://settings/about", "Settings");
    s.browser.active_tab = Some(tab);
    let version = Version::parse("0.2.0").unwrap_or_default();
    s.parts.updates.set(Phase::Ready(version));
    tell_ready(s, version);
})];

pub(crate) fn action(_s: &mut State, _action: &str, _tx: &mut Tx) -> bool {
    false
}

pub(crate) fn event(_s: &mut State, _event: &EngineEvent) -> bool {
    false
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    Vec::new()
}

pub(crate) fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    let Some(next) = s.parts.updates.0.borrow().next else {
        return false;
    };
    if !s.parts.privacy.leads() {
        return false;
    }
    let now = Instant::now();
    if now < next {
        tx.wake_after(next - now);
        return false;
    }
    s.parts.updates.0.borrow_mut().next = Some(now + OFTEN);
    tx.wake_after(OFTEN);
    if s.config.text("general.updates") == "off" || s.parts.updates.is_ready() {
        return false;
    }
    look(s, false);
    true
}

/// Asks for the latest release. `asked` is a person who waits for the answer.
fn look(s: &mut State, asked: bool) {
    if s.parts.updates.is_busy() {
        return;
    }
    s.parts.updates.set(Phase::Looking);
    let base = solene_update::releases_url();
    let list = format!("{base}/latest/download/update.json");
    let signature = format!("{list}.sig");
    fetch(s, list, move |s, list| {
        let list = match list {
            Ok(list) => list,
            Err(why) => return s.parts.updates.fail(why),
        };
        fetch(s, signature, move |s, signature| {
            let release = signature.and_then(|signature| solene_update::read(&list, &signature));
            match release {
                Ok(release) => found(s, release, asked),
                Err(why) => s.parts.updates.fail(why),
            }
        });
    });
}

fn fetch(
    s: &mut State,
    url: String,
    then: impl FnOnce(&mut State, Result<Vec<u8>, String>) + 'static,
) {
    s.query(
        |request_id| EngineCommand::Fetch {
            request_id,
            url,
            max_bytes: LIST_BYTES,
        },
        |s, event| then(s, fetched(event)),
    );
}

fn fetched(event: EngineEvent) -> Result<Vec<u8>, String> {
    match event {
        EngineEvent::Fetched {
            status: 200,
            bytes,
            error,
            ..
        } if error.is_empty() => Ok(bytes),
        EngineEvent::Fetched { status, error, .. } if error.is_empty() => {
            Err(format!("GitHub answered with error {status}."))
        }
        _ => Err("GitHub can't be reached.".into()),
    }
}

fn found(s: &mut State, release: Release, asked: bool) {
    let folder = s.parts.updates.0.borrow().folder.clone();
    s.background(
        move || {
            let _ = std::fs::create_dir_all(&folder);
            let _ = std::fs::write(folder.join(LOOKED), "");
        },
        |_, ()| {},
    );
    if release.version <= solene_update::this_version() {
        return s.parts.updates.set(Phase::Latest);
    }
    let itself = can_install(s, &release);
    if itself && (asked || s.config.text("general.updates") == "install") {
        return load(s, release);
    }
    let version = release.version;
    s.parts.updates.set(Phase::Released(release.clone()));
    let told = s.parts.updates.0.borrow_mut().told.replace(version);
    if asked || told == Some(version) {
        return;
    }
    let notice = Notice::new(format!("Solene {version} is out")).icon(&icons::DOWNLOAD);
    s.notify(if itself {
        notice.action("Install", move |s, _| load(s, release.clone()))
    } else {
        let page = release.page();
        notice.action("What's new", move |s, _| {
            open_url(s, &page, Place::NewTab);
        })
    });
}

fn can_install(s: &State, release: &Release) -> bool {
    let shared = s.parts.updates.0.borrow();
    let itself = shared
        .installed
        .as_ref()
        .is_some_and(Installed::updates_itself);
    itself && release.download().is_some()
}

fn load(s: &mut State, release: Release) {
    // The notice and the settings both have a button.
    if matches!(
        *s.parts.updates.phase(),
        Phase::Loading(_) | Phase::Ready(_)
    ) {
        return;
    }
    let (installed, folder) = {
        let shared = s.parts.updates.0.borrow();
        let Some(installed) = shared.installed.clone() else {
            return;
        };
        (installed, shared.folder.join("download"))
    };
    let Some(file) = release.download().cloned() else {
        return;
    };
    let version = release.version;
    s.parts.updates.set(Phase::Loading(version));
    let url = release.url(&file);
    let max_bytes = file.size;
    let work = {
        let (installed, folder, file) = (installed.clone(), folder.clone(), file.clone());
        move || {
            if installed.has(&folder, version, &file) {
                return Ok(None);
            }
            let room = installed.make_room(&folder, version);
            room.map(Some).map_err(|error| error.to_string())
        }
    };
    s.background(work, move |s, room| {
        let room = match room {
            Ok(Some(room)) => room,
            Ok(None) => return ready(s, &installed, &folder, version),
            Err(why) => return s.parts.updates.fail(why),
        };
        let path = room.file.display().to_string();
        let command = |request_id| EngineCommand::FetchFile {
            request_id,
            url,
            max_bytes,
            path,
        };
        s.query(command, move |s, event| {
            if let Err(why) = fetched(event) {
                return s.parts.updates.fail(why);
            }
            let work = {
                let installed = installed.clone();
                move || installed.install(&room, version, &file)
            };
            s.background(work, move |s, done| match done {
                Ok(()) => ready(s, &installed, &folder, version),
                Err(why) => s.parts.updates.fail(why),
            });
        });
    });
}

fn ready(s: &mut State, installed: &Installed, folder: &std::path::Path, version: Version) {
    if installed.way == Way::Setup {
        solene_update::after_quit(Some(installed.downloaded(folder, version)), None);
    }
    s.parts.updates.set(Phase::Ready(version));
    tell_ready(s, version);
}

fn tell_ready(s: &mut State, version: Version) {
    s.notify(
        Notice::new(format!("Solene {version} is ready"))
            .icon(&icons::DOWNLOAD)
            .action("Restart", restart),
    );
}

pub(crate) fn restart(s: &mut State, tx: &mut Tx) {
    let launcher = {
        let shared = s.parts.updates.0.borrow();
        shared.installed.as_ref().map(Installed::launcher)
    };
    if let Some(launcher) = launcher.filter(|_| s.parts.updates.is_ready()) {
        solene_update::after_quit(None, Some(launcher));
        s.send_closing_extension_window_report();
        tx.quit();
    }
}

/// The state of things, with what can be done about it.
pub(crate) fn status(s: &State, t: &ThemeTokens) -> El {
    let shared = s.parts.updates.0.borrow();
    let button = |label: &str, act: fn(&mut State, &mut Tx)| {
        ui::button(t, "settings-update", label.to_string(), Tone::Normal, act)
    };
    let check = |s: &mut State, _: &mut Tx| look(s, true);
    let (title, note, control) = match &shared.phase {
        Phase::Idle if shared.installed.is_none() => {
            let note = "Only a Solene that was released looks for a newer one.";
            let title = "This is a development build".to_string();
            (title, note.into(), rune::el())
        }
        Phase::Idle => (
            "Updates".to_string(),
            String::new(),
            button("Check now", check),
        ),
        Phase::Looking => ("Looking for updates".into(), String::new(), rune::el()),
        Phase::Latest => {
            let note = "There is nothing newer.";
            (
                "Solene is up to date".into(),
                note.into(),
                button("Check again", check),
            )
        }
        Phase::Loading(version) => {
            let note = "You can go on. Solene says when it is ready.";
            (format!("Getting Solene {version}"), note.into(), rune::el())
        }
        Phase::Ready(version) => {
            let note =
                "Your tabs come back after a restart. You can also go on and close Solene later.";
            let control = button("Restart", restart);
            (format!("Solene {version} is ready"), note.into(), control)
        }
        Phase::Failed(why) => {
            let title = "The update didn't work".to_string();
            (title, why.clone(), button("Try again", check))
        }
        Phase::Released(release) => {
            let title = format!("Solene {} is out", release.version);
            if can_install(s, release) {
                (title, String::new(), button("Install", install))
            } else {
                let way = shared.installed.as_ref().map(|installed| &installed.way);
                let control = button("What's new", show_release);
                (title, by_others(way), control)
            }
        }
    };
    ui::setting_row(t, &title, &note, control)
}

/// Who brings new versions when Solene doesn't.
fn by_others(way: Option<&Way>) -> String {
    match way {
        Some(Way::Package(name)) if name == "aur" => {
            "It comes with your next update of packages from the AUR.".into()
        }
        Some(Way::Package(name)) if name == "portable" => {
            "Solene runs from a folder that you unpacked, so you replace it yourself.".into()
        }
        Some(Way::Package(name)) => format!("Install the new .{name} from the release page."),
        _ => "This release has no files for your computer.".into(),
    }
}

fn install(s: &mut State, _: &mut Tx) {
    let Phase::Released(release) = s.parts.updates.phase().clone() else {
        return;
    };
    load(s, release);
}

fn show_release(s: &mut State, _: &mut Tx) {
    let Phase::Released(release) = s.parts.updates.phase().clone() else {
        return;
    };
    open_url(s, &release.page(), Place::NewTab);
}
