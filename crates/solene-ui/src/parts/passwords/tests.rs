//! Passwords go only where they belong, and only when somebody asks.

use std::sync::Arc;

use rune::{Env, Key, KeyEvent, Mods, Runtime};
use solene_core::ViewId;
use solene_engine::{EngineCommand, LoginField, LoginKind, SubmittedLogin};

use super::*;
use crate::state::next_test_id;
use crate::state::tests::{CommandLog, fake_state, take_commands};

const SITE: &str = "https://shop.example";
const VIEW: ViewId = ViewId::new(77);

struct Page {
    rt: Runtime<Shell>,
    log: CommandLog,
    t: f64,
}

impl Page {
    fn new() -> Self {
        let (mut s, log, _) = fake_state();
        crate::parts::tools::scene_page(&mut s, 77);
        let mut rt = Runtime::new(
            Shell::from(s),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.on_key = Some(crate::shell::key);
        let mut page = Self { rt, log, t: 0.0 };
        page.run();
        page
    }
    fn run(&mut self) {
        for _ in 0..4 {
            self.t += 0.02;
            self.rt.frame(self.t);
        }
    }
    fn send(&mut self, event: EngineEvent) {
        self.rt.update(|s, _| {
            s.handle_engine_event(event);
        });
        self.run();
    }
    fn click(&mut self, key: &str) {
        assert!(self.has(key), "no {key}");
        self.rt.click(key);
        self.run();
    }
    fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }
    fn press(&mut self, key: Key) {
        self.rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        self.run();
    }
    fn login(&mut self, user: &str, password: &str) {
        self.send(EngineEvent::LoginSubmitted(SubmittedLogin {
            view_id: VIEW,
            origin: SITE.into(),
            kind: LoginKind::Login,
            username: user.into(),
            password: password.into(),
        }));
    }
    fn focus(&mut self, origin: &str, fresh: bool) {
        self.send(EngineEvent::LoginFieldFocused(LoginField {
            view_id: VIEW,
            document: "d1".into(),
            origin: origin.into(),
            x: 40.0,
            y: 60.0,
            width: 200.0,
            height: 30.0,
            is_password: true,
            is_new_password: fresh,
            by_user: true,
        }));
    }
    fn kept(&self, user: &str) -> Option<String> {
        let login = Login {
            origin: SITE.into(),
            user: user.into(),
        };
        let keyring: Arc<dyn crate::keyring::Keyring> =
            crate::parts::privacy::keyring(&self.rt.state);
        let secret = keyring.get(&login.attributes()).unwrap();
        secret.map(|secret| secret.expose().to_string())
    }
    fn filled(&self) -> Vec<(String, String, String)> {
        take_commands(&self.log)
            .into_iter()
            .filter_map(|command| match command {
                EngineCommand::FillLogin {
                    origin,
                    username,
                    password,
                    ..
                } => Some((origin, username, password)),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn a_login_is_kept_only_after_a_yes_and_asked_about_once() {
    let mut page = Page::new();
    page.login("robin", "first");
    assert!(page.has("password-ask"));
    assert_eq!(page.kept("robin"), None);
    page.click("password-ask-save");
    assert_eq!(page.kept("robin").as_deref(), Some("first"));
    page.login("robin", "first");
    assert!(!page.has("password-ask"), "nothing changed");
    page.login("robin", "second");
    page.click("password-ask-save");
    assert_eq!(page.kept("robin").as_deref(), Some("second"));
    page.login("other", "third");
    page.click("password-ask-never");
    page.login("other", "third");
    assert!(!page.has("password-ask"));
    assert_eq!(page.kept("other"), None);
}

#[test]
fn a_private_window_and_a_switched_off_setting_keep_nothing() {
    let mut page = Page::new();
    page.rt.update(|s, _| s.private_window = true);
    page.login("robin", "first");
    assert!(!page.has("password-ask"));
    page.rt.update(|s, _| {
        s.private_window = false;
        s.config
            .set("passwords.save", solene_core::Value::Bool(false));
    });
    page.login("robin", "first");
    assert!(!page.has("password-ask"));
}

#[test]
fn only_the_same_origin_is_offered_and_only_a_choice_fills() {
    let mut page = Page::new();
    page.login("robin", "first");
    page.click("password-ask-save");
    take_commands(&page.log);
    for other in [
        "http://shop.example",
        "https://evil-shop.example",
        "https://a.shop.example",
    ] {
        page.focus(other, false);
        assert!(!page.has("login-offer"), "{other}");
    }
    page.focus(SITE, false);
    assert!(page.has("login-offer-0"));
    assert!(page.filled().is_empty(), "nothing before a choice");
    page.click("login-offer-0");
    let wanted = (SITE.to_string(), "robin".to_string(), "first".to_string());
    assert_eq!(page.filled(), std::slice::from_ref(&wanted));
    assert!(!page.has("login-offer"));
    // By keyboard, while the page has the focus.
    page.focus(SITE, false);
    page.rt.update(|_, tx| tx.focus("page-surface", true));
    page.run();
    page.press(Key::Down);
    page.press(Key::Enter);
    assert_eq!(page.filled(), [wanted]);
    page.focus(SITE, false);
    page.press(Key::Escape);
    assert!(!page.has("login-offer"));
}

#[test]
fn a_new_account_gets_a_strong_password() {
    let mut page = Page::new();
    page.focus(SITE, true);
    page.click("login-offer-new");
    let filled = page.filled();
    assert_eq!(filled.len(), 1);
    assert!(filled[0].2.len() >= 16);
}

#[test]
fn the_page_shows_changes_and_removes_with_a_way_back() {
    let mut page = Page::new();
    page.login("robin", "first");
    page.click("password-ask-save");
    page.rt.update(|s, tx| {
        assert!(crate::state::run_action(s, "passwords.open", None, tx));
    });
    page.run();
    let texts = |page: &Page| format!("{:?}", page.rt.accessibility_tree().nodes);
    assert!(!texts(&page).contains("first"));
    page.click("login-0-eye");
    assert!(page.rt.state.parts.passwords.page.shows("first"));
    page.click("login-0-menu");
    page.click("login-0-edit");
    page.rt.update(|s, _| {
        s.parts.passwords.form.user = rune::TextEdit::new("renamed".to_string());
        s.parts.passwords.form.password = rune::TextEdit::new("changed".to_string());
    });
    page.run();
    page.click("login-save");
    assert_eq!(page.kept("robin"), None);
    assert_eq!(page.kept("renamed").as_deref(), Some("changed"));
    page.click("login-0-menu");
    page.rt.click("login-0-remove");
    assert_eq!(page.kept("renamed"), None);
    page.rt.update(|s, tx| {
        let notice = s.notices.pop().expect("a notice");
        (notice.action.expect("undo").run)(s, tx);
    });
    page.run();
    assert_eq!(page.kept("renamed").as_deref(), Some("changed"));
}

#[test]
fn an_export_of_another_browser_adds_what_is_missing() {
    let name = format!(
        "solene-logins-{}-{}.csv",
        std::process::id(),
        next_test_id()
    );
    let path = std::env::temp_dir().join(name);
    std::fs::write(
        &path,
        "url,username,password\nhttps://shop.example/in,robin,old\nhttps://shop.example/,kim,new\n",
    )
    .unwrap();
    let mut page = Page::new();
    page.login("robin", "first");
    page.click("password-ask-save");
    let file = path.clone();
    page.rt.update(|s, _| page::import_file(s, file));
    page.run();
    std::fs::remove_file(path).unwrap();
    assert_eq!(page.kept("robin").as_deref(), Some("first"));
    assert_eq!(page.kept("kim").as_deref(), Some("new"));
}

#[test]
fn every_screen_passes_the_accessibility_check() {
    for (name, scene) in SCENES {
        let mut page = Page::new();
        page.rt.update(|s, _| scene(s));
        page.run();
        let issues: Vec<_> = page
            .rt
            .a11y_audit_with(&rune::A11yAuditOptions::all())
            .into_iter()
            // The page keeps the keyboard while its list is open, see `offer::key`.
            .filter(|issue| {
                !(issue.rule == rune::A11yAuditRule::FocusRoleMismatch
                    && issue.role == "list-box-option")
            })
            .filter(|issue| {
                issue
                    .key
                    .as_deref()
                    .is_some_and(|key| key.starts_with("login") || key.starts_with("password"))
            })
            .collect();
        assert!(issues.is_empty(), "{name}: {issues:#?}");
    }
}
