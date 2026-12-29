//! Passwords: kept in the desktop's keyring, offered in login forms, asked
//! about after a login. Solene itself writes none of them to disk.

mod ask;
mod csv;
mod edit;
mod offer;
mod page;
#[cfg(test)]
mod tests;

use rune::{Cx, El, Tx};
use solene_engine::EngineEvent;

use crate::keyring::{Answer, Attributes, KeyringError, Secret, attributes};
use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;

pub(crate) use offer::key;

/// Who can log in where. The password itself stays in the keyring until it is
/// needed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Login {
    pub(crate) origin: String,
    pub(crate) user: String,
}

impl Login {
    fn attributes(&self) -> Attributes {
        attributes(&[
            ("kind", "login"),
            ("origin", &self.origin),
            ("username", &self.user),
        ])
    }

    fn label(&self) -> String {
        let host = crate::state::host_of_url(&self.origin);
        format!("Password for {host} (Solene)")
    }
}

#[derive(Default)]
enum Known {
    #[default]
    Unasked,
    Asked,
    Here(Vec<Login>),
    Failed(KeyringError),
}

#[derive(Default)]
pub(crate) struct Ui {
    known: Known,
    offer: offer::Ui,
    ask: Option<ask::Ask>,
    page: page::Ui,
    form: edit::Form,
}

pub(crate) const SCENES: &[SceneEntry] = &[
    ("passwords", |s| page::scene(s)),
    ("passwords-empty", |s| page::scene_empty(s)),
    ("password-edit", |s| {
        page::scene(s);
        edit::scene(s);
    }),
    ("password-save", |s| ask::scene(s)),
    ("password-offer", |s| offer::scene(s)),
];

/// Read who is in the keyring, once. That can make the desktop ask to unlock
/// it, so it waits for a login form or the page.
fn load(s: &mut State) {
    if matches!(s.parts.passwords.known, Known::Unasked | Known::Failed(_)) {
        s.parts.passwords.known = Known::Asked;
        reload(s);
    }
}

fn reload(s: &mut State) {
    s.with_keyring(
        |keyring| keyring.list(&attributes(&[("kind", "login")])),
        |s, answer| {
            s.parts.passwords.known = match answer {
                Ok(entries) => {
                    let mut all: Vec<Login> = entries
                        .into_iter()
                        .filter_map(|mut entry| {
                            Some(Login {
                                origin: entry.attributes.remove("origin")?,
                                user: entry.attributes.remove("username")?,
                            })
                        })
                        .collect();
                    all.sort();
                    all.dedup();
                    Known::Here(all)
                }
                Err(error) => Known::Failed(error),
            };
        },
    );
}

fn known(s: &State) -> &[Login] {
    match &s.parts.passwords.known {
        Known::Here(all) => all,
        _ => &[],
    }
}

fn password_of(
    s: &mut State,
    login: &Login,
    then: impl FnOnce(&mut State, Answer<Option<Secret>>) + 'static,
) {
    let wanted = login.attributes();
    s.with_keyring(move |keyring| keyring.get(&wanted), then);
}

/// Keep a login; `old` goes when the name or the site changed.
fn keep(
    s: &mut State,
    login: Login,
    old: Option<Login>,
    secret: Secret,
    then: impl FnOnce(&mut State, Answer<()>) + 'static,
) {
    let gone = old.filter(|old| *old != login);
    s.with_keyring(
        move |keyring| {
            // The new one first: a failure in between loses nothing.
            keyring.set(&login.label(), &login.attributes(), &secret)?;
            if let Some(gone) = gone {
                keyring.delete(&gone.attributes())?;
            }
            Ok(())
        },
        |s, answer| {
            reload(s);
            then(s, answer);
        },
    );
}

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    if action != "passwords.open" {
        return false;
    }
    s.close_popover(tx);
    s.navigate_active("solene://passwords");
    true
}

pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
    match event {
        EngineEvent::LoginSubmitted(login) => ask::submitted(s, login),
        EngineEvent::LoginFieldFocused(field) => offer::focused(s, field),
        EngineEvent::LoginFieldBlurred { .. } | EngineEvent::LoadStarted { .. } => {
            offer::close(s);
            false
        }
        EngineEvent::ViewClosed { view_id } => ask::left(s, *view_id),
        _ => false,
    }
}

pub(crate) fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    page::poll(s, tx)
}

pub(crate) fn page(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>, path: &str) -> Option<El> {
    (path.split(['/', '?', '#']).next() == Some("passwords")).then(|| page::page(s, t))
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    [offer::view(s, t), ask::view(s, t), edit::dialog(s, t)]
        .into_iter()
        .flatten()
        .collect()
}
