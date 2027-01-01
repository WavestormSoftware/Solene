//! "Add to Solene" on the pages of addons.mozilla.org and the Chrome Web
//! Store. The page of addons.mozilla.org has a button that is made to work. The
//! Chrome Web Store has none for Solene, so a small card over its page offers one,
//! from the address and the store's own answer.

use std::path::{Path, PathBuf};

use rune::{El, Tx, row};
use solene_core::ViewId;
use solene_engine::{DownloadAction, DownloadChange, DownloadEntry, DownloadStatus, EngineCommand};
use solene_services::addons::{
    self, Addon, Listing, MAX_LISTING_BYTES, MAX_PACKAGE_BYTES, Store, StorePage,
};

use super::defaults::{fetch, with};
use crate::icons;
use crate::state::{Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Tone, sp};

/// What the store offers on the page in front.
pub(super) struct Offer {
    page: StorePage,
    /// `None` while the store is asked, and for a theme.
    found: Option<(Addon, Listing)>,
    adding: bool,
    /// The user closed the card.
    closed: bool,
    /// The page whose own button was made to work.
    prepared: Option<ViewId>,
}

fn in_front(s: &State) -> Option<StorePage> {
    StorePage::of(&s.browser.active_tab()?.url)
}

fn current<'a>(s: &'a mut State, page: &StorePage) -> Option<&'a mut Offer> {
    let offer = s.parts.extras.extensions.offer.as_mut();
    offer.filter(|offer| offer.page == *page)
}

fn version_here<'a>(s: &'a State, addon: &Addon) -> Option<&'a str> {
    let mut all = s.extensions.installed.iter();
    let here = all.find(|extension| extension.id == addon.id && !extension.removed)?;
    Some(&here.version)
}

fn is_current(s: &State, (addon, listing): &(Addon, Listing)) -> bool {
    version_here(s, addon).is_some_and(|here| !addons::is_newer(&listing.version, here))
}

pub(super) fn poll(s: &mut State) {
    if s.private_window || s.extensions.frozen_for_scene || !with(s, |all| all.is_open()) {
        return;
    }
    let tab = s.browser.active_tab();
    if tab.is_some_and(|tab| addons::is_package(&tab.url)) {
        // On its way back to the page of the store.
        return;
    }
    let page = in_front(s);
    let known = s.parts.extras.extensions.offer.as_ref();
    if known.map(|offer| &offer.page) != page.as_ref() {
        s.parts.extras.extensions.offer = page.map(|page| {
            ask(s, page.clone());
            Offer {
                page,
                found: None,
                adding: false,
                closed: false,
                prepared: None,
            }
        });
    }
    prepare(s);
}

fn ask(s: &mut State, page: StorePage) {
    fetch(
        s,
        page.listing_url(),
        MAX_LISTING_BYTES,
        move |s, answer| {
            // Without an answer there is nothing to offer. The store's own page
            // says what is wrong.
            let read = answer.and_then(|answer| addons::read_page(&page, &answer));
            if let (Ok(Some(found)), Some(offer)) = (read, current(s, &page)) {
                offer.found = Some(found);
            }
        },
    );
}

/// Without this, addons.mozilla.org tells the user to get another browser. The
/// page keeps its look; its button leads to the package that the page already
/// links to, and [`take_download`] adds that.
const BUTTON: &str = r#"(() => {
    const text = "Add to Solene";
    const fix = () => {
        const link = document.querySelector(".InstallButtonWrapper-download-link");
        if (!link || !link.href) return;
        for (const button of document.querySelectorAll(".GetFirefoxButton-button")) {
            if (button.href !== link.href) button.href = link.href;
            button.removeAttribute("target");
            const words = document.createTreeWalker(button, NodeFilter.SHOW_TEXT);
            for (let first = true; words.nextNode(); first = false) {
                const wanted = first ? text : "";
                if (words.currentNode.data !== wanted) words.currentNode.data = wanted;
            }
        }
        for (const note of document.querySelectorAll(".GetFirefoxButton-callout, .InstallButtonWrapper-download"))
            if (note.style.display !== "none") note.style.display = "none";
    };
    fix();
    new MutationObserver(fix).observe(document.documentElement, { childList: true, subtree: true, characterData: true });
    return "";
})()"#;

fn prepare(s: &mut State) {
    let Some(tab) = s.browser.active_tab() else {
        return;
    };
    let ready = matches!(tab.navigation.load, solene_core::LoadState::Loaded);
    let view = tab.view;
    let Some(offer) = s.parts.extras.extensions.offer.as_mut() else {
        return;
    };
    let Some(view) = view.filter(|_| ready) else {
        // The next document has a button of its own.
        offer.prepared = None;
        return;
    };
    let wanted = offer.found.is_some() && offer.page.store == Store::Mozilla;
    if !wanted || offer.prepared == Some(view) {
        return;
    }
    offer.prepared = Some(view);
    s.query(
        |request_id| EngineCommand::RunScript {
            request_id,
            view_id: view,
            source: BUTTON.into(),
        },
        |_, _| {},
    );
}

fn add(s: &mut State) {
    let found = s.parts.extras.extensions.offer.as_ref();
    let found = found.and_then(|offer| offer.found.as_ref());
    if found.is_some_and(|found| is_current(s, found)) {
        s.notify(Notice::new("This extension is already in Solene").icon(&icons::PUZZLE));
        return;
    }
    let Some(offer) = s.parts.extras.extensions.offer.as_mut() else {
        return;
    };
    let Some((mut addon, listing)) = offer.found.clone().filter(|_| !offer.adding) else {
        return;
    };
    offer.adding = true;
    let page = offer.page.clone();
    if addon.name.is_empty() {
        addon.name = name(s, &addon);
    }
    let url = listing.url.clone();
    fetch(s, url, MAX_PACKAGE_BYTES, move |s, answer| {
        let one = addon.clone();
        keep(
            s,
            answer,
            move |dir, package| addons::keep_package(dir, &one, &listing, package),
            move |s, kept| {
                if let Some(offer) = current(s, &page) {
                    offer.adding = false;
                }
                if let Ok(path) = &kept {
                    super::defaults::offer(s, &addon, path.clone(), true);
                }
                install(s, kept);
            },
        );
    });
}

/// Write a package down, away from the window's thread.
fn keep(
    s: &mut State,
    answer: Result<Vec<u8>, String>,
    write: impl FnOnce(&Path, &[u8]) -> Result<PathBuf, String> + Send + 'static,
    then: impl FnOnce(&mut State, Result<PathBuf, String>) + 'static,
) {
    let dir = with(s, |all| all.folder());
    s.background(
        move || {
            let dir = dir.ok_or("there is no folder for it")?;
            write(&dir, &answer?)
        },
        then,
    );
}

/// The engine reads the package and asks the user, with what it may do.
fn install(s: &mut State, kept: Result<PathBuf, String>) {
    match kept {
        Ok(path) => {
            s.install_extension(&path);
            if let Some(why) = s.extensions.install_error.take() {
                s.notify(Notice::new(why).icon(&icons::PUZZLE));
            }
        }
        Err(why) => {
            let text = format!("The extension can't be added: {why}");
            s.notify(Notice::new(text).icon(&icons::PUZZLE));
        }
    }
}

/// Whether a download became an extension instead of a file.
pub(crate) fn is_taken(s: &State, id: u64) -> bool {
    with(s, |all| all.taken_downloads.contains(&id))
}

/// A package that somebody clicks on addons.mozilla.org is meant to be added,
/// not to lie in a folder. Says whether this download is one, now or before.
pub(crate) fn take_download(s: &mut State, change: DownloadChange, one: &DownloadEntry) -> bool {
    let taken = with(s, |all| all.taken_downloads.contains(&one.id));
    if taken {
        // A small one can be there before the engine hears that it isn't wanted.
        if change == DownloadChange::Updated && one.status == DownloadStatus::Completed {
            let _ = std::fs::remove_file(&one.destination);
            s.download_action(one.id, DownloadAction::Remove);
        }
        return true;
    }
    if change != DownloadChange::Added || one.is_private || s.private_window {
        return false;
    }
    // Every window hears of it. The one whose tab went to the package has it:
    // the tab keeps that address until the engine knows that it is a file.
    let on_store = s.browser.tabs.iter().any(|tab| tab.url == one.url);
    if !on_store || !addons::is_package(&one.url) || !with(s, |all| all.is_open()) {
        return false;
    }
    with(s, |all| all.taken_downloads.insert(one.id));
    s.download_action(one.id, DownloadAction::Cancel);
    s.download_action(one.id, DownloadAction::Remove);
    let offered = s.parts.extras.extensions.offer.as_ref();
    let newest = offered.and_then(|offer| offer.found.as_ref());
    if newest.is_some_and(|(_, listing)| listing.url == one.url) {
        add(s);
    } else {
        // An older version, chosen by hand. It stays as it is.
        let addon = newest.map(|(addon, _)| addon.clone());
        fetch(s, one.url.clone(), MAX_PACKAGE_BYTES, move |s, answer| {
            keep(s, answer, addons::keep_chosen, move |s, kept| {
                if let (Ok(path), Some(addon)) = (&kept, &addon) {
                    super::defaults::offer(s, addon, path.clone(), false);
                }
                install(s, kept);
            });
        });
    }
    true
}

fn name(s: &State, addon: &Addon) -> String {
    if !addon.name.is_empty() {
        return addon.name.clone();
    }
    // "Dark Reader - Chrome Web Store"
    let title = s.browser.active_tab().map_or("", |tab| tab.title.as_str());
    match title.rsplit_once(" - ") {
        Some((name, _)) if !name.trim().is_empty() => name.trim().to_string(),
        _ => "This extension".to_string(),
    }
}

fn has_card(s: &State) -> bool {
    let offer = s.parts.extras.extensions.offer.as_ref();
    offer.is_some_and(|offer| {
        let wanted = |found| !is_current(s, found);
        offer.page.store != Store::Mozilla
            && !offer.closed
            && offer.found.as_ref().is_some_and(wanted)
    })
}

/// A small card over the page of an extension that has no button for Solene.
pub(crate) fn card(s: &State, t: &ThemeTokens) -> Option<El> {
    let offer = s.parts.extras.extensions.offer.as_ref();
    let offer = offer.filter(|_| has_card(s))?;
    let (addon, _) = offer.found.as_ref()?;
    let name = name(s, addon);
    let coming = offer.adding || s.extensions.install_pending;
    let label = match (coming, version_here(s, addon).is_some()) {
        (true, _) => "Adding…",
        (false, true) => "Update",
        (false, false) => "Add to Solene",
    };
    let card = row()
        .role("region")
        .label("Extension store")
        .min_h(44.0)
        .py(sp(t, 6.0))
        .pl(sp(t, 16.0))
        .pr(sp(t, 6.0))
        .gap(sp(t, 10.0))
        .center_y()
        .child(ui::glyph(&icons::PUZZLE, ui::ICON, t.accent))
        .child(
            ui::plain(t, name, ui::size::BODY, ui::MEDIUM, t.text)
                .max_w(280.0)
                .truncate(),
        )
        .child(ui::button_if(
            t,
            "store-add",
            label,
            Tone::Primary,
            !coming,
            |s, _| add(s),
        ))
        .child(
            IconButton::new("store-close", "Dismiss", &icons::X)
                .small()
                .build(t, |s: &mut State, tx: &mut Tx| {
                    if let Some(offer) = &mut s.parts.extras.extensions.offer {
                        offer.closed = true;
                    }
                    tx.motion(s.motion().standard());
                }),
        );
    Some(
        ui::popover(t, "store-offer", card)
            .transition(rune::Transition::offset(0.0, 16.0).combined(rune::Transition::opacity())),
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::{CommandLog, fake_state, take_commands};
    use super::*;
    use solene_core::RequestId;
    use solene_engine::EngineEvent;

    /// Of "abc".
    const SHA: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const PAGE: &str = "https://addons.mozilla.org/en-US/firefox/addon/dark/";
    const FILE: &str = "https://addons.mozilla.org/firefox/downloads/file/1/dark-1.0.xpi";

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
        crate::parts::privacy::finish_jobs(s);
    }

    fn installed(log: &CommandLog) -> Option<PathBuf> {
        take_commands(log)
            .into_iter()
            .find_map(|command| match command {
                EngineCommand::ExtensionInstall {
                    path, unattended, ..
                } => {
                    assert!(!unattended, "the user is asked");
                    Some(path.into())
                }
                _ => None,
            })
    }

    fn list(s: &mut State, ids: &[&str]) {
        let all: Vec<_> = ids
            .iter()
            .map(|id| serde_json::json!({"id": id, "name": "Dark", "version": "1.0", "enabled": true}))
            .collect();
        let json = serde_json::json!({ "extensions": all }).to_string();
        assert!(s.apply_extensions_state_json(&json));
    }

    struct Dir(PathBuf);

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// On the page of an extension, with the store's answer.
    fn on_page(name: &str) -> (State, CommandLog, Dir) {
        let (mut s, log, _) = fake_state();
        let name = format!("solene-stores-{}-{name}", std::process::id());
        let dir = Dir(std::env::temp_dir().join(name));
        s.parts.extras.extensions.use_folder(dir.0.clone());
        let tab = s.browser.active_tab_id().unwrap();
        s.browser.tab_mut(tab).unwrap().url = PAGE.into();
        poll(&mut s);
        assert!(!is_found(&s), "not before the store answered");
        let (request, url) = fetched(&log).expect("asks the store");
        assert!(url.contains("/addon/dark/"), "{url}");
        let listing = serde_json::json!({"guid": "dark@example", "type": "extension",
            "name": {"en-US": "Dark"}, "current_version": {"version": "1.0",
            "file": {"url": FILE, "hash": format!("sha256:{SHA}"), "size": 3}}});
        answer(&mut s, request, listing.to_string().as_bytes());
        assert!(is_found(&s));
        assert!(!has_card(&s), "the page has its own button");
        (s, log, dir)
    }

    fn is_found(s: &State) -> bool {
        let offer = s.parts.extras.extensions.offer.as_ref();
        offer.is_some_and(|offer| offer.found.is_some())
    }

    #[test]
    fn only_a_store_without_a_button_gets_a_card() {
        let (mut s, _log, _dir) = on_page("card");
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        let url = format!("https://chromewebstore.google.com/detail/dark-reader/{id}");
        let page = StorePage::of(&url).expect("a page of the store");
        assert!(page.store != Store::Mozilla);
        let offer = s.parts.extras.extensions.offer.as_mut().unwrap();
        offer.page = page;
        assert!(card(&s, &ThemeTokens::neutral_light()).is_some());
        list(&mut s, &["dark@example"]);
        assert!(!has_card(&s), "it is in Solene");
        list(&mut s, &[]);
        assert!(has_card(&s));
        s.parts.extras.extensions.offer.as_mut().unwrap().closed = true;
        assert!(!has_card(&s));
    }

    #[test]
    fn an_extension_of_a_store_is_added_and_kept_up_to_date() {
        let (mut s, log, dir) = on_page("add");
        add(&mut s);
        add(&mut s);
        let (request, url) = fetched(&log).unwrap();
        assert_eq!(url, FILE);
        assert_eq!(fetched(&log), None, "once is enough");
        answer(&mut s, request, b"abc");
        let path = installed(&log).expect("asks the user");
        assert_eq!(std::fs::read(&path).unwrap(), b"abc");
        let saved = || addons::Saved::load(&dir.0).from_stores;
        assert!(saved().is_empty(), "not before it is there");
        list(&mut s, &["dark@example"]);
        super::super::defaults::poll(&mut s);
        assert_eq!(saved()["dark@example"].name, "Dark");
        assert!(!path.exists());
        // The daily look at the extensions of Solene.
        take_commands(&log);
        add(&mut s);
        assert_eq!(fetched(&log), None, "it is here");
        s.extension_remove("dark@example");
        assert!(saved().is_empty());
        // Another page has nothing to add.
        let tab = s.browser.active_tab_id().unwrap();
        s.browser.tab_mut(tab).unwrap().url = "https://example.org/".into();
        poll(&mut s);
        assert!(!is_found(&s));
    }

    #[test]
    fn a_no_changes_nothing_about_an_extension_that_is_here() {
        let (mut s, log, dir) = on_page("no");
        let json = r#"{"extensions":[{"id":"dark@example","name":"Dark","version":"0.9","enabled":true}]}"#;
        assert!(s.apply_extensions_state_json(json));
        add(&mut s);
        let (request, _) = fetched(&log).unwrap();
        answer(&mut s, request, b"abc");
        let path = installed(&log).unwrap();
        super::super::defaults::poll(&mut s);
        assert!(path.exists(), "the engine still reads it");
        super::super::declined(&s);
        list(&mut s, &["dark@example"]);
        super::super::defaults::poll(&mut s);
        assert!(!path.exists());
        assert!(addons::Saved::load(&dir.0).from_stores.is_empty());
    }

    #[test]
    fn a_damaged_package_is_never_installed() {
        let (mut s, log, _dir) = on_page("damaged");
        add(&mut s);
        let (request, _) = fetched(&log).unwrap();
        answer(&mut s, request, b"not it");
        assert!(installed(&log).is_none());
        assert!(s.notices.iter().any(|one| one.text.contains("damaged")));
    }

    #[test]
    fn a_package_clicked_on_the_store_is_added_and_not_kept_as_a_file() {
        let (mut s, log, dir) = on_page("click");
        let entry = |id: u64, url: &str| DownloadEntry {
            id,
            url: url.into(),
            destination: "/tmp/x.xpi".into(),
            status: DownloadStatus::InProgress,
            is_private: false,
            downloaded_size: 0,
            total_size: None,
            can_resume: false,
            can_retry: false,
            waiting_to_retry: false,
            bytes_per_second: 0,
            error: None,
        };
        let old = "https://addons.mozilla.org/firefox/downloads/file/0/dark-0.9.xpi";
        let tab = s.browser.active_tab_id().unwrap();
        // So it is while the engine finds out that this is a file.
        s.browser.tab_mut(tab).unwrap().url = old.into();
        poll(&mut s);
        assert!(is_found(&s));
        for change in [DownloadChange::Added, DownloadChange::Updated] {
            s.handle_engine_event(EngineEvent::DownloadChanged {
                change,
                download: entry(7, old),
            });
        }
        assert!(s.downloads.entries.is_empty());
        let (request, url) = fetched(&log).unwrap();
        assert_eq!(url, old, "the version the user chose");
        answer(&mut s, request, b"old one");
        assert!(installed(&log).is_some());
        list(&mut s, &["dark@example"]);
        super::super::defaults::poll(&mut s);
        let saved = addons::Saved::load(&dir.0);
        assert!(saved.held.contains("dark@example") && saved.from_stores.is_empty());
        // Files from elsewhere are files.
        s.on_download_changed(DownloadChange::Added, entry(8, "https://example.org/x.xpi"));
        assert_eq!(s.downloads.entries.len(), 1);
    }
}
