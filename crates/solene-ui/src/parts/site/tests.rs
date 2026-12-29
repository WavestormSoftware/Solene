//! What the panel says and what it sends, with an engine that only listens.

use rune::{Env, Runtime};
use solene_core::RequestId;
use solene_engine::{EngineCommand, PermissionSetting, SitePermission};
use solene_store::sites;

use super::*;
use crate::parts::toolbar::SITE;
use crate::state::tests::{CommandLog, fake_state, take_commands};

const VIEW: ViewId = ViewId::new(7);
const URL: &str = "https://news.shop.example/today";

fn window() -> (Runtime<Shell>, CommandLog) {
    let (mut s, log, _) = fake_state();
    let tab = s.browser.active_tab_id().unwrap();
    s.browser.set_view(tab, Some(VIEW));
    load(&mut s, URL);
    let shell = Shell::from(s);
    let mut rt = Runtime::new(
        shell,
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    (rt, log)
}

fn load(s: &mut State, url: &str) {
    s.handle_engine_event(EngineEvent::LoadStarted {
        view_id: VIEW,
        url: url.into(),
    });
    s.handle_engine_event(EngineEvent::LoadFinished {
        view_id: VIEW,
        url: url.into(),
    });
}

fn asked(log: &CommandLog) -> RequestId {
    let id = take_commands(log).into_iter().rev().find_map(|command| {
        let EngineCommand::GetSiteInfo { request_id, .. } = command else {
            return None;
        };
        Some(request_id)
    });
    id.expect("the engine was asked about the site")
}

fn tell(s: &mut State, request_id: RequestId, info: SiteInfo) {
    s.handle_engine_event(EngineEvent::SiteInfoResult {
        request_id,
        view_id: VIEW,
        info,
    });
}

fn press(rt: &mut Runtime<Shell>, key: &str, t: f64) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(t);
}

fn open(rt: &mut Runtime<Shell>, log: &CommandLog, info: SiteInfo) {
    rt.update(|s, tx| {
        s.toggle_popover(SITE, tx);
        opened(s);
    });
    let id = asked(log);
    rt.update(|s, _| tell(s, id, info));
    rt.frame(5.0);
    rt.frame(9.0);
}

#[test]
fn the_lock_waits_for_the_engine_and_a_late_answer_does_not_count() {
    let (mut rt, log) = window();
    let first = asked(&log);
    assert!(connection(&rt.state) == Connection::Unknown);
    rt.update(|s, _| load(s, "https://other.example/"));
    let second = asked(&log);
    rt.update(|s, _| tell(s, first, secure()));
    assert!(connection(&rt.state) == Connection::Unknown);
    rt.update(|s, _| tell(s, second, secure()));
    assert!(connection(&rt.state) == Connection::Secure);
    // The next page has to earn it again.
    rt.update(|s, _| {
        s.handle_engine_event(EngineEvent::LoadStarted {
            view_id: VIEW,
            url: URL.into(),
        });
    });
    assert!(connection(&rt.state) == Connection::Unknown);
}

#[test]
fn a_permission_goes_to_the_engine_for_this_origin() {
    let (mut rt, log) = window();
    let info = SiteInfo {
        permissions: vec![SitePermission {
            permission: PermissionKind::Camera,
            setting: PermissionSetting::Allow,
        }],
        ..secure()
    };
    open(&mut rt, &log, info);
    assert!(rt.find("site-microphone").is_none(), "not in use here");
    press(&mut rt, "site-camera-block", 10.0);
    assert!(take_commands(&log).iter().any(|command| matches!(
        command,
        EngineCommand::SetSitePermission {
            origin,
            permission: PermissionKind::Camera,
            setting: PermissionSetting::Block,
            ..
        } if origin == "https://news.shop.example"
    )));
    press(&mut rt, "site-permissions", 11.0);
    rt.frame(14.0);
    assert!(rt.find("site-microphone").is_some());
}

#[test]
fn clearing_takes_two_presses_and_covers_the_whole_domain() {
    let (mut rt, log) = window();
    open(&mut rt, &log, secure());
    let cleared = |log: &CommandLog| {
        take_commands(log).into_iter().find_map(|command| {
            let EngineCommand::ClearSite { site, .. } = command else {
                return None;
            };
            Some(site)
        })
    };
    press(&mut rt, "site-clear", 10.0);
    assert_eq!(cleared(&log), None);
    rt.frame(12.0);
    press(&mut rt, "site-clear", 13.0);
    assert_eq!(cleared(&log).as_deref(), Some("shop.example"));
}

#[test]
fn the_switches_are_remembered_for_the_site() {
    let (mut rt, log) = window();
    open(&mut rt, &log, secure());
    press(&mut rt, "site-sound", 10.0);
    press(&mut rt, "site-popups", 11.0);
    let kept = rt.state.store.sites();
    assert_eq!(kept.get(URL, &sites::MUTED), Some(true));
    assert_eq!(kept.get(URL, &sites::POPUPS), Some(true));
    assert!(rt.state.browser.active_tab().unwrap().muted);
    press(&mut rt, "site-sound", 12.0);
    assert_eq!(rt.state.store.sites().get(URL, &sites::MUTED), None);
    assert!(!rt.state.browser.active_tab().unwrap().muted);
}
