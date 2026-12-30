//! Preferences, proxy and filter lists.

use solene_core::Value;
use solene_engine::{AutoplayMode, BlockList, DnsMode, PageScheme, ProxyMode, ProxyOptions};

use super::*;
use crate::keyring::{KeyringError, Secret, attributes};

fn preferences(commands: &[EngineCommand]) -> Vec<&Preferences> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::SetPreferences { preferences, .. } => Some(preferences),
            _ => None,
        })
        .collect()
}

fn proxies(commands: &[EngineCommand]) -> Vec<&ProxyOptions> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::SetProxy { proxy, .. } => Some(proxy),
            _ => None,
        })
        .collect()
}

#[test]
fn preferences_go_out_at_the_start_and_when_one_changes() {
    let (mut s, log) = window(&[
        ("pages.languages", words("nl, en")),
        ("privacy.autoplay", words("block")),
        ("privacy.dns", words("quad9")),
        ("pages.zoom", Value::Int(120)),
        ("privacy.gpc", Value::Bool(false)),
        ("privacy.popups", words("allow")),
    ]);
    s.parts.privacy.drawn(true);
    start(&mut s);
    let commands = take_commands(&log);
    let [sent] = preferences(&commands)[..] else {
        panic!("one message expected");
    };
    assert_eq!(sent.languages, ["nl", "en"]);
    assert_eq!(sent.autoplay, AutoplayMode::BlockAll);
    assert_eq!(sent.dns_mode, DnsMode::OverHttps);
    assert_eq!(sent.default_zoom, 1.2);
    assert_eq!(sent.page_scheme, PageScheme::Dark);
    assert!(!sent.global_privacy_control && !sent.block_popups);
    assert!(sent.javascript && sent.content_blocking);
    tick(&mut s);
    assert!(preferences(&take_commands(&log)).is_empty());
    s.parts.privacy.drawn(false);
    tick(&mut s);
    let commands = take_commands(&log);
    assert_eq!(preferences(&commands)[0].page_scheme, PageScheme::Light);
}

#[test]
fn one_window_speaks_and_the_next_takes_over() {
    let (mut first, log) = window(&[]);
    start(&mut first);
    take_commands(&log);
    let (mut second, second_log) = window(&[("privacy.gpc", Value::Bool(false))]);
    second.parts.privacy = first.parts.privacy.sibling();
    assert!(first.parts.privacy.leads() && !second.parts.privacy.leads());
    tick(&mut second);
    assert!(take_commands(&second_log).is_empty());
    drop(first);
    tick(&mut second);
    assert_eq!(preferences(&take_commands(&second_log)).len(), 1);
}

#[test]
fn pages_wait_for_the_proxy_and_follow_the_setting() {
    let (mut s, log) = window(&[]);
    assert!(is_ready(&s), "nothing to wait for before the start");
    start(&mut s);
    assert!(!is_ready(&s), "the desktop hasn't answered");
    tick(&mut s);
    assert!(is_ready(&s));
    assert_eq!(proxies(&take_commands(&log))[0].mode, ProxyMode::None);

    configure(
        &mut s,
        &[
            ("network.proxy", words("private")),
            ("network.proxy_url", words("socks5h://127.0.0.1:9050")),
        ],
    );
    tick(&mut s);
    assert!(proxies(&take_commands(&log)).is_empty(), "not private");
    s.set_private_window(true);
    tick(&mut s);
    tick(&mut s);
    let commands = take_commands(&log);
    let sent = proxies(&commands)[0];
    assert_eq!(sent.url, "socks5h://127.0.0.1:9050");
    assert_eq!(sent.bypass, ["localhost", "127.0.0.1"]);
}

#[test]
fn a_wrong_proxy_address_never_means_a_direct_connection() {
    let (mut s, log) = window(&[
        ("network.proxy", words("manual")),
        ("network.proxy_url", words("proxy.example")),
    ]);
    start(&mut s);
    let commands = take_commands(&log);
    let sent = proxies(&commands)[0];
    assert_eq!(sent.mode, ProxyMode::Manual);
    assert_eq!(sent.url, "socks5h://127.0.0.1:1");
    assert!(notices(&s)[0].contains("check your proxy address"));
}

const PROXY: &[(&str, &str)] = &[
    ("network.proxy", "manual"),
    ("network.proxy_url", "http://proxy.example:3128"),
    ("network.proxy_user", "me"),
];

fn with_proxy() -> (State, CommandLog) {
    let settings: Vec<_> = PROXY.iter().map(|(key, to)| (*key, words(to))).collect();
    window(&settings)
}

#[test]
fn the_proxy_password_lives_in_the_keyring_and_stays_with_its_proxy() {
    let (mut s, log) = with_proxy();
    set_proxy_password(&mut s, "hunter2".into());
    start(&mut s);
    tick(&mut s);
    let commands = take_commands(&log);
    assert_eq!(proxies(&commands).last().unwrap().password, "hunter2");
    let account = attributes(&[
        ("type", "proxy"),
        ("server", "http://proxy.example:3128"),
        ("user", "me"),
    ]);
    let kept = keyring(&s).get(&account).unwrap();
    assert_eq!(kept, Some(Secret::new("hunter2".into())));
    let file = std::fs::read_to_string(s.config_store.path()).unwrap_or_default();
    assert!(!file.contains("hunter2"));

    configure(
        &mut s,
        &[("network.proxy_url", words("http://other.example"))],
    );
    tick(&mut s);
    tick(&mut s);
    let commands = take_commands(&log);
    let other = proxies(&commands).last().copied().unwrap();
    assert_eq!(
        (other.url.as_str(), other.password.as_str()),
        ("http://other.example:80", "")
    );

    // Coming back finds it again, without typing.
    configure(&mut s, &[("network.proxy_url", words(PROXY[1].1))]);
    for _ in 0..3 {
        tick(&mut s);
    }
    let commands = take_commands(&log);
    assert_eq!(proxies(&commands).last().unwrap().password, "hunter2");
}

#[test]
fn without_a_keyring_the_password_lasts_for_the_session() {
    let (mut s, log) = with_proxy();
    let broken = Memory::default();
    *broken.broken.lock().unwrap() = Some(KeyringError::NoService);
    s.parts.privacy.shared.borrow_mut().keyring = Arc::new(broken);
    set_proxy_password(&mut s, "hunter2".into());
    tick(&mut s);
    assert_eq!(
        notices(&s),
        ["Kept until you close Solene. This desktop has no keyring."]
    );
    let commands = take_commands(&log);
    assert_eq!(proxies(&commands).last().unwrap().password, "hunter2");
}

// ---------------------------------------------------------------- lists

fn fetches(commands: &[EngineCommand]) -> Vec<(solene_core::RequestId, String)> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::Fetch {
                request_id, url, ..
            } => Some((*request_id, url.clone())),
            _ => None,
        })
        .collect()
}

fn lists(commands: &[EngineCommand]) -> Vec<&BlockList> {
    commands
        .iter()
        .filter_map(|command| match command {
            EngineCommand::SetBlockList { list, .. } => Some(list),
            _ => None,
        })
        .collect()
}

fn with_folder(settings: &[(&str, Value)]) -> (State, CommandLog, Dir) {
    let (mut s, log) = window(settings);
    let dir = Dir::new();
    s.parts
        .privacy
        .shared
        .borrow_mut()
        .blocking
        .open(dir.0.clone());
    start(&mut s);
    tick(&mut s);
    (s, log, dir)
}

/// Let the downloads go on until one asks the engine.
fn next_fetch(s: &mut State, log: &CommandLog) -> Option<(solene_core::RequestId, String)> {
    for _ in 0..4 {
        hurry(s);
        tick(s);
        let commands = take_commands(log);
        let mut found = fetches(&commands);
        assert!(found.len() <= 1, "one at a time");
        if let Some(found) = found.pop() {
            return Some(found);
        }
    }
    None
}

fn answer(s: &mut State, request_id: solene_core::RequestId, text: &str, error: &str) {
    s.handle_engine_event(EngineEvent::Fetched {
        request_id,
        status: 200,
        bytes: text.as_bytes().to_vec(),
        error: error.into(),
    });
}

#[test]
fn lists_come_one_by_one_and_are_there_at_the_next_start() {
    let (mut s, log, dir) = with_folder(&[]);
    assert!(fetches(&take_commands(&log)).is_empty(), "pages go first");
    let (id, url) = next_fetch(&mut s, &log).expect("a download");
    assert!(url.starts_with("https://"));
    assert!(status(&s).updating);
    hurry(&s);
    tick(&mut s);
    assert!(fetches(&take_commands(&log)).is_empty(), "still busy");
    answer(&mut s, id, "! Title: x\n||ads.example^\n", "");
    tick(&mut s);
    let commands = take_commands(&log);
    let [list] = lists(&commands)[..] else {
        panic!("one list expected");
    };
    assert!(list.enabled && list.bytes.ends_with(b"||ads.example^\n"));
    assert_eq!(status(&s).rules, 1);
    let (_, second) = next_fetch(&mut s, &log).expect("the next one");
    assert_ne!(second, url);

    // Another start reads the file, without a download.
    let (mut again, log) = window(&[]);
    let shared = again.parts.privacy.shared.clone();
    shared.borrow_mut().blocking.open(dir.0.clone());
    start(&mut again);
    tick(&mut again);
    let commands = take_commands(&log);
    assert_eq!(lists(&commands).len(), 1);
    assert!(fetches(&commands).is_empty());

    // Off takes it away, and strict asks for more.
    configure(&mut again, &[("privacy.adblock", words("off"))]);
    tick(&mut again);
    let commands = take_commands(&log);
    let removed =
        |command: &EngineCommand| matches!(command, EngineCommand::RemoveBlockList { .. });
    assert_eq!(
        commands.iter().filter(|command| removed(command)).count(),
        1
    );
    assert!(
        preferences(&commands)
            .iter()
            .all(|sent| !sent.content_blocking)
    );
    assert_eq!(next_fetch(&mut again, &log), None);
}

#[test]
fn a_failed_download_waits_and_keeps_the_old_list() {
    let (mut s, log, _dir) = with_folder(&[]);
    let (id, first) = next_fetch(&mut s, &log).unwrap();
    answer(&mut s, id, "", "no route to host");
    let problem = status(&s).error.unwrap();
    assert!(problem.contains("tries again"), "{problem}");
    let mut later = Vec::new();
    while let Some((id, url)) = next_fetch(&mut s, &log) {
        later.push(url);
        assert!(later.len() < 50, "it never rests");
        // A login page of a public network.
        answer(&mut s, id, "<!doctype html><title>Sign in</title>", "");
        tick(&mut s);
        let commands = take_commands(&log);
        assert!(lists(&commands).is_empty());
    }
    assert!(!later.contains(&first), "asked again at once");
    assert!(status(&s).error.unwrap().contains("web page"));
    update_now(&mut s);
    assert!(next_fetch(&mut s, &log).is_some(), "the user may insist");
}

#[test]
fn a_slow_download_does_not_hold_back_the_settings() {
    let own = "https://lists.example/mine.txt";
    let custom = Value::List(vec![own.into()]);
    let (mut s, log, _dir) = with_folder(&[("privacy.adblock_custom", custom)]);
    let mut fetch = next_fetch(&mut s, &log).unwrap();
    while fetch.1 != own {
        answer(&mut s, fetch.0, "||ads.example^\n", "");
        fetch = next_fetch(&mut s, &log).unwrap();
    }
    let has_own = |s: &State| {
        status(s)
            .lists
            .iter()
            .any(|list| list.id.starts_with("custom-"))
    };
    assert!(has_own(&s));
    configure(
        &mut s,
        &[("privacy.adblock_custom", Value::List(Vec::new()))],
    );
    tick(&mut s);
    assert!(!has_own(&s), "the switch waits for a server");
    assert!(status(&s).updating);
    hurry(&s);
    tick(&mut s);
    assert!(fetches(&take_commands(&log)).is_empty(), "two at once");
    // The answer for a list that is gone.
    answer(&mut s, fetch.0, "||late.example^\n", "");
    tick(&mut s);
    assert!(lists(&take_commands(&log)).is_empty());
    assert_eq!(status(&s).error, None);
    assert!(!has_own(&s) && !status(&s).updating);
}

#[test]
fn a_list_that_comes_in_after_off_stays_in_the_folder() {
    let (mut s, log, _dir) = with_folder(&[]);
    let (id, _) = next_fetch(&mut s, &log).unwrap();
    configure(&mut s, &[("privacy.adblock", words("off"))]);
    tick(&mut s);
    answer(&mut s, id, "||ads.example^\n", "");
    tick(&mut s);
    assert!(lists(&take_commands(&log)).is_empty());
    configure(&mut s, &[("privacy.adblock", words("standard"))]);
    tick(&mut s);
    assert_eq!(lists(&take_commands(&log)).len(), 1);
}

#[test]
fn private_windows_use_lists_but_never_fetch_any() {
    let (mut s, log, _dir) = with_folder(&[]);
    s.set_private_window(true);
    update_now(&mut s);
    assert_eq!(next_fetch(&mut s, &log), None);
}

#[test]
fn a_window_that_closes_leaves_its_download_to_the_next() {
    let (mut first, log, _dir) = with_folder(&[]);
    let mut second = window(&[]).0;
    second.parts.privacy = first.parts.privacy.sibling();
    assert!(next_fetch(&mut first, &log).is_some());
    drop(first);
    assert!(!second.parts.privacy.shared.borrow().blocking.is_busy());
    tick(&mut second);
}

#[test]
fn own_lists_and_rules_reach_the_engine() {
    let own = "https://lists.example/mine.txt";
    let custom = Value::List(vec![own.into(), "http://plain.example/x".into()]);
    let (mut s, log, _dir) = with_folder(&[("privacy.adblock_custom", custom)]);
    assert!(status(&s).error.unwrap().contains("https://"));
    let mut seen = Vec::new();
    while let Some((id, url)) = next_fetch(&mut s, &log) {
        seen.push(url);
        answer(&mut s, id, "||ads.example^\n", "");
    }
    assert!(seen.iter().any(|url| url == own));

    take_commands(&log);
    let wrong = set_my_rules(&mut s, "||mine.example^\nx.org##[\n".into());
    assert_eq!(wrong[0].line, 2);
    let commands = take_commands(&log);
    let sent = commands.iter().find_map(|command| match command {
        EngineCommand::SetBlockRules { rules, .. } => Some(rules.as_str()),
        _ => None,
    });
    // The first line is Solene's own repair of a page.
    let (repair, rules) = sent.and_then(|rules| rules.split_once('\n')).unwrap();
    assert!(repair.contains("redirect=nooptext"), "{repair}");
    assert_eq!(rules, "||mine.example^");
}

#[test]
fn blocking_and_scripts_have_a_switch_for_each_site() {
    let (mut s, log) = window(&[]);
    let page = "https://www.news.example/today";
    assert!(blocking_for_site(&s, page));
    set_blocking_for_site(&mut s, page, false);
    assert!(!blocking_for_site(&s, "http://news.example"));
    let switched = |commands: Vec<EngineCommand>| -> Vec<(String, bool)> {
        let sites = commands.into_iter().filter_map(|command| match command {
            EngineCommand::SetBlockingForSite { site, enabled, .. } => Some((site, enabled)),
            _ => None,
        });
        sites.collect()
    };
    let both = |on: bool| {
        vec![
            ("news.example".to_string(), on),
            ("www.news.example".to_string(), on),
        ]
    };
    assert_eq!(switched(take_commands(&log)), both(false));
    set_blocking_for_site(&mut s, page, true);
    assert_eq!(switched(take_commands(&log)), both(true));

    set_scripts_for_site(&mut s, page, false);
    assert!(!scripts_for_site(&s, page));
    let rules = take_commands(&log)
        .into_iter()
        .find_map(|command| match command {
            EngineCommand::SetBlockRules { rules, .. } => Some(rules),
            _ => None,
        });
    assert!(
        rules
            .unwrap()
            .contains("|https://news.example^$csp=script-src 'none'")
    );
}

#[test]
fn blocked_requests_count_once_for_all_windows() {
    let (mut first, _log) = window(&[]);
    let (mut second, _) = window(&[]);
    second.parts.privacy = first.parts.privacy.sibling();
    second.store = first.store.clone();
    for private in [false, true] {
        for s in [&mut first, &mut second] {
            s.handle_engine_event(EngineEvent::RequestsBlocked { count: 3, private });
        }
    }
    let status = status(&first);
    assert_eq!((status.blocked_today, status.blocked_total), (3, 3));
}
