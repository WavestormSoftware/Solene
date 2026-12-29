//! HTTPS, settings per site, and forgetting.

use solene_core::{LoadState, Value};
use solene_engine::{ClearDataOptions, EngineError};
use solene_store::{ClearRange, sites};

use super::*;

fn held(s: &State) -> bool {
    let load = &s.browser.active_tab().unwrap().navigation.load;
    let warned = matches!(load, LoadState::Failed { message } if message.starts_with("HTTPS-only"));
    assert_eq!(warned, is_held(s, active(s)));
    warned
}

#[test]
fn typed_addresses_try_https_and_fall_back_once() {
    let (mut s, log) = window(&[]);
    s.navigate_active("http://old.example/page");
    assert_eq!(
        navigated(&take_commands(&log)),
        ["https://old.example/page"]
    );
    s.handle_engine_event(started("https://old.example/page"));
    s.handle_engine_event(failed("https://old.example/page", "SSL handshake failed"));
    assert_eq!(navigated(&take_commands(&log)), ["http://old.example/page"]);
    // It is remembered, also when the http page fails.
    s.handle_engine_event(failed("http://old.example/page", "Connection refused"));
    assert!(navigated(&take_commands(&log)).is_empty());
    s.navigate_active("http://old.example/two");
    assert_eq!(navigated(&take_commands(&log)), ["http://old.example/two"]);
}

#[test]
fn an_address_without_a_scheme_can_fall_back_and_https_cannot() {
    let (mut s, log) = window(&[]);
    typed(&mut s, "old-site.com".into());
    let url = crate::state::normalize_address_input("old-site.com", &s.config);
    s.navigate_active(&url);
    let commands = take_commands(&log);
    let secure = navigated(&commands)[0].to_string();
    assert!(secure.starts_with("https://old-site.com"));
    s.handle_engine_event(failed(&secure, "Connection refused"));
    let commands = take_commands(&log);
    assert!(navigated(&commands)[0].starts_with("http://old-site.com"));

    s.navigate_active("https://safe.example/");
    take_commands(&log);
    s.handle_engine_event(failed("https://safe.example/", "Connection refused"));
    assert!(navigated(&take_commands(&log)).is_empty(), "downgraded");
}

#[test]
fn no_upgrade_where_https_is_rare_and_no_retry_where_it_cannot_help() {
    let (mut s, log) = window(&[]);
    for url in [
        "http://localhost:3000/",
        "http://192.168.0.1/",
        "http://nas/",
        "http://printer.local/",
    ] {
        s.navigate_active(url);
        assert_eq!(navigated(&take_commands(&log)), [url]);
    }
    s.navigate_active("http://typo.example/");
    take_commands(&log);
    s.handle_engine_event(failed("https://typo.example/", "Could not resolve host"));
    assert!(navigated(&take_commands(&log)).is_empty());
    configure(&mut s, &[("privacy.https", words("off"))]);
    s.navigate_active("http://plain.example/");
    assert_eq!(navigated(&take_commands(&log)), ["http://plain.example/"]);
}

#[test]
fn always_warns_before_http_and_lets_the_user_go_on() {
    let (mut s, log) = window(&[("privacy.https", words("always"))]);
    // A link in a page.
    s.handle_engine_event(started("http://old.example/a"));
    assert_eq!(navigated(&take_commands(&log)), ["https://old.example/a"]);
    s.handle_engine_event(failed("https://old.example/a", "Connection refused"));
    assert!(held(&s));
    assert!(navigated(&take_commands(&log)).is_empty());
    // Late events of the page behind it change nothing.
    s.handle_engine_event(EngineEvent::TitleChanged {
        view_id: VIEW,
        title: "Old".into(),
    });
    assert!(held(&s));

    let tab = active(&s);
    continue_to_site(&mut s, tab);
    assert_eq!(navigated(&take_commands(&log)), ["http://old.example/a"]);
    s.handle_engine_event(started("http://old.example/a"));
    s.handle_engine_event(arrived("http://old.example/a"));
    assert!(!held(&s));
    // Another port is another server, and other hosts still wait.
    s.navigate_active("http://other.example:8080/");
    assert!(held(&s));
    s.navigate_active("http://localhost:8080/");
    assert!(!held(&s));
}

#[test]
fn a_site_that_sends_https_back_to_http_does_not_go_round() {
    let (mut s, log) = window(&[("privacy.https", words("always"))]);
    s.navigate_active("http://loop.example/");
    s.handle_engine_event(started("https://loop.example/"));
    take_commands(&log);
    s.handle_engine_event(arrived("http://loop.example/"));
    assert!(held(&s));
    assert!(navigated(&take_commands(&log)).is_empty());
}

fn zooms(commands: &[EngineCommand]) -> Vec<f64> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::SetZoom { zoom, .. } => Some(*zoom),
            _ => None,
        })
        .collect()
}

fn user_zooms(s: &mut State, zoom: f64) {
    crate::parts::tools::zoom_in(s);
    s.handle_engine_event(EngineEvent::ZoomChanged {
        view_id: VIEW,
        zoom,
    });
}

#[test]
fn zoom_belongs_to_the_site() {
    let (mut s, log) = window(&[]);
    s.handle_engine_event(arrived("https://a.example/1"));
    user_zooms(&mut s, 1.5);
    let stored = |s: &State, url: &str| s.store.sites().get(url, &sites::ZOOM);
    assert_eq!(stored(&s, "https://a.example/2"), Some(1.5));
    take_commands(&log);
    s.handle_engine_event(arrived("https://b.example/"));
    assert_eq!(zooms(&take_commands(&log)), [1.0]);
    s.handle_engine_event(EngineEvent::ZoomChanged {
        view_id: VIEW,
        zoom: 1.0,
    });
    assert_eq!(stored(&s, "https://b.example/"), None, "not the user");
    s.handle_engine_event(arrived("https://a.example/3"));
    assert_eq!(zooms(&take_commands(&log)), [1.5]);
    user_zooms(&mut s, 1.0);
    assert_eq!(stored(&s, "https://a.example/"), None, "back to normal");
}

#[test]
fn private_windows_leave_no_zoom_behind() {
    let (mut s, _log) = window(&[]);
    s.set_private_window(true);
    s.handle_engine_event(arrived("https://a.example/1"));
    user_zooms(&mut s, 1.5);
    assert!(s.store.sites().list().is_empty());
}

#[test]
fn a_muted_site_gives_the_sound_back_when_it_is_left() {
    let (mut s, log) = window(&[]);
    let sites = s.store.sites();
    sites.set("https://loud.example", &sites::MUTED, Some(true));
    let muted = |log: &CommandLog| -> Vec<bool> {
        let commands = take_commands(log).into_iter();
        let muted = commands.filter_map(|command| match command {
            EngineCommand::SetMuted { muted, .. } => Some(muted),
            _ => None,
        });
        muted.collect()
    };
    s.handle_engine_event(arrived("https://loud.example/"));
    assert_eq!(muted(&log), [true]);
    s.handle_engine_event(arrived("https://calm.example/"));
    assert_eq!(muted(&log), [false]);
}

#[test]
fn popups_follow_the_site_before_the_setting() {
    let (mut s, _log) = window(&[]);
    let page = "https://a.example/";
    assert!(!popups_allowed(&s, page));
    s.store.sites().set(page, &sites::POPUPS, Some(true));
    assert!(popups_allowed(&s, page) && !popups_allowed(&s, "https://b.example"));
    configure(&mut s, &[("privacy.popups", words("allow"))]);
    s.store.sites().set(page, &sites::POPUPS, Some(false));
    assert!(!popups_allowed(&s, page) && popups_allowed(&s, "https://b.example"));
}

#[test]
fn history_can_be_off() {
    let (mut s, log) = window(&[("privacy.history", Value::Bool(false))]);
    let url = "https://a.example/";
    let finished = || EngineEvent::LoadFinished {
        view_id: VIEW,
        url: url.into(),
    };
    s.handle_engine_event(finished());
    assert!(s.store.history().is_empty());
    let forgets = |command: &EngineCommand| matches!(command, EngineCommand::HistoryRemove { url: gone, .. } if gone == url);
    assert!(take_commands(&log).iter().any(forgets));
    configure(&mut s, &[("privacy.history", Value::Bool(true))]);
    s.handle_engine_event(finished());
    assert!(!s.store.history().is_empty());
}

fn cleared(commands: &[EngineCommand]) -> Vec<(solene_core::RequestId, ClearDataOptions)> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::ClearData {
                request_id,
                options,
            } => Some((*request_id, *options)),
            _ => None,
        })
        .collect()
}

#[test]
fn clearing_reaches_the_store_and_the_engine_and_reports() {
    let (mut s, log) = window(&[]);
    let site = "https://a.example/";
    s.store
        .history()
        .record_visit(site, "", solene_store::Transition::Link);
    s.store.sites().set(site, &sites::MUTED, Some(true));
    let told = Rc::new(Cell::new(None));
    let tell = Rc::clone(&told);
    let what = [Forget::History, Forget::Cache];
    clear_data(&mut s, &what, ClearRange::LastDay, move |_, result| {
        tell.set(Some(result.is_ok()));
    });
    assert!(s.store.history().is_empty());
    assert_eq!(s.store.sites().list().len(), 1, "not asked for");
    let commands = take_commands(&log);
    let (request_id, options) = cleared(&commands)[0];
    assert!(options.history && options.cache);
    assert!(!options.cookies_and_storage && !options.downloads);
    let day_ago = solene_store::now() / 1000 - 24 * 3600;
    assert!((options.since_unix - day_ago).abs() < 5);
    assert_eq!(told.get(), None);
    s.handle_engine_event(EngineEvent::Reply {
        request_id,
        reply: Err(EngineError::Closed),
    });
    assert_eq!(told.get(), Some(false));

    // Nothing for the engine to do.
    let tell = Rc::clone(&told);
    clear_data(
        &mut s,
        &[Forget::Sites],
        ClearRange::All,
        move |_, result| {
            tell.set(Some(result.is_ok()));
        },
    );
    assert_eq!(told.get(), Some(true));
    assert!(cleared(&take_commands(&log)).is_empty());
}

#[test]
fn closing_clears_once_and_never_hangs() {
    let what = Value::List(vec!["history".into(), "cookies".into(), "nonsense".into()]);
    let (mut s, log) = window(&[("privacy.clear_on_exit", what)]);
    s.store
        .history()
        .record_visit("https://a.example/", "", solene_store::Transition::Link);
    let begin = Instant::now();
    // This engine never answers.
    on_exit(&mut s);
    assert!(begin.elapsed().as_secs() < 2);
    assert!(s.store.history().is_empty());
    let commands = take_commands(&log);
    let (_, options) = cleared(&commands)[0];
    assert_eq!(options.since_unix, 0);
    assert!(options.cookies_and_storage && options.history && !options.cache);
    on_exit(&mut s);
    assert!(cleared(&take_commands(&log)).is_empty());

    let (mut s, log) = window(&[]);
    on_exit(&mut s);
    assert!(cleared(&take_commands(&log)).is_empty(), "nothing chosen");
}
