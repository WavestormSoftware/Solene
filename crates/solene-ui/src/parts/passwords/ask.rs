//! "Save this password?" after a login. It waits beside the page and never
//! takes the keyboard.

use rune::{El, KeyEvent, TextEdit, Transition, Tx, col, el, row};
use solene_core::{TabId, ViewId};
use solene_engine::SubmittedLogin;
use solene_store::SiteKey;

use super::{Known, Login, keep, password_of};
use crate::icons;
use crate::keyring::Secret;
use crate::state::{Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, IconButton, MEDIUM, REGULAR, STRONG, Tone, size, sp};

/// The user never wants to be asked here again.
pub(super) const NEVER: SiteKey<bool> = SiteKey::new("passwords_never");
const WIDE: f32 = 340.0;

pub(super) struct Ask {
    tab: TabId,
    origin: String,
    user: TextEdit,
    password: Secret,
    shown: bool,
    /// There is one already, with another password.
    replaces: bool,
}

pub(super) fn submitted(s: &mut State, login: &SubmittedLogin) -> bool {
    let Some(tab) = s.tab_for_view(login.view_id) else {
        return false;
    };
    let never = s.store.sites().get(&login.origin, &NEVER) == Some(true);
    if s.private_window
        || !s.handles_passwords("passwords.save")
        || login.password.is_empty()
        || never
    {
        return false;
    }
    let who = Login {
        origin: login.origin.clone(),
        user: login.username.trim().to_string(),
    };
    let password = Secret::new(login.password.clone());
    password_of(s, &who.clone(), move |s, answer| {
        let old = match answer {
            Ok(old) => old,
            // Without a keyring there is nothing to offer.
            Err(error) => {
                s.parts.passwords.known = Known::Failed(error);
                return;
            }
        };
        if old.as_ref() == Some(&password) {
            return;
        }
        s.parts.passwords.ask = Some(Ask {
            tab,
            origin: who.origin,
            user: TextEdit::new(who.user),
            password,
            shown: false,
            replaces: old.is_some(),
        });
    });
    true
}

pub(super) fn left(s: &mut State, view: ViewId) -> bool {
    let tab = s.tab_for_view(view);
    let gone = |ask: &Ask| tab == Some(ask.tab) || s.browser.tab(ask.tab).is_none();
    if s.parts.passwords.ask.as_ref().is_some_and(gone) {
        s.parts.passwords.ask = None;
        return true;
    }
    false
}

fn close(s: &mut State, tx: &mut Tx) {
    s.parts.passwords.ask = None;
    tx.motion(s.motion().standard());
}

fn save(s: &mut State, tx: &mut Tx) {
    let Some(ask) = s.parts.passwords.ask.take() else {
        return;
    };
    tx.motion(s.motion().standard());
    let login = Login {
        origin: ask.origin,
        user: ask.user.text.trim().to_string(),
    };
    keep(s, login, None, ask.password, |s, answer| {
        s.notify(match answer {
            Ok(()) => Notice::new("Password saved in your keyring").icon(&icons::KEY_ROUND),
            Err(error) => Notice::new(format!("The password was not saved. {error}"))
                .icon(&icons::CIRCLE_ALERT),
        });
    });
}

fn never(s: &mut State, tx: &mut Tx) {
    if let Some(ask) = &s.parts.passwords.ask {
        s.store.sites().set(&ask.origin, &NEVER, Some(true));
    }
    close(s, tx);
}

fn slot(s: &mut State) -> &mut TextEdit {
    // The field is only there while the question is.
    static MISSING: &str = "the question is open";
    &mut s.parts.passwords.ask.as_mut().expect(MISSING).user
}

pub(super) fn view(s: &State, t: &ThemeTokens) -> Option<El> {
    let ask = s.parts.passwords.ask.as_ref()?;
    if s.browser.active_tab_id() != Some(ask.tab) {
        return None;
    }
    let [x, y, w, _] = s.tab_rect(ask.tab)?;
    let host = crate::parts::site::origin_name(&ask.origin, false, &ask.origin);
    let title = if ask.replaces {
        "Update this password?"
    } else {
        "Save this password?"
    };
    let shown = if ask.shown {
        ask.password.expose().to_string()
    } else {
        "\u{2022}".repeat(12)
    };
    let eye = if ask.shown {
        &icons::EYE_OFF
    } else {
        &icons::EYE
    };
    let eye_name = if ask.shown {
        "Hide password"
    } else {
        "Show password"
    };
    let password = ui::rounded(
        t,
        row()
            .w_full()
            .h(ui::CONTROL)
            .pl(sp(t, 12.0))
            .pr(3.0)
            .center_y()
            .fill(t.address_bg)
            .child(
                ui::plain(t, shown, size::BODY, REGULAR, t.text)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(
                IconButton::new("password-ask-eye", eye_name, eye)
                    .small()
                    .build(t, |s, _| {
                        if let Some(ask) = &mut s.parts.passwords.ask {
                            ask.shown = !ask.shown;
                        }
                    }),
            ),
        t.radius_button,
    );
    let user = Field::new("password-ask-user", "User name", &ask.user)
        .hint("User name")
        .build(
            t,
            slot,
            |_, _| {},
            |s, event: &KeyEvent, tx| {
                let enter = ui::is_enter(event);
                if enter {
                    save(s, tx);
                }
                enter
            },
        );
    let head = row()
        .w_full()
        .gap(sp(t, 12.0))
        .items_start()
        .child(
            row()
                .pt(3.0)
                .child(ui::glyph(&icons::KEY_ROUND, ui::ICON, t.text_secondary)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(ui::words(t, title, size::BODY, STRONG, t.text).role("heading"))
                .child(ui::plain(t, host, size::SMALL, MEDIUM, t.text_muted).truncate()),
        )
        .child(
            IconButton::new("password-ask-close", "Not now", &icons::X)
                .small()
                .build(t, close),
        );
    let name = if ask.replaces { "Update" } else { "Save" };
    let body = col()
        .w(WIDE)
        .padding(sp(t, 16.0))
        .gap(sp(t, 12.0))
        .child(head)
        .child(user)
        .child(password)
        .child(
            row()
                .w_full()
                .pt(sp(t, 4.0))
                .gap(sp(t, 8.0))
                .child(ui::button(
                    t,
                    "password-ask-never",
                    "Never here",
                    Tone::Quiet,
                    never,
                ))
                .child(ui::grow())
                .child(ui::button(
                    t,
                    "password-ask-save",
                    name,
                    Tone::Primary,
                    save,
                )),
        );
    let card = ui::popover(t, "password-ask", body)
        .role("dialog")
        .label(title)
        .transition(Transition::scale(0.97).combined(Transition::opacity()))
        .transition_motion(t.motion.standard(), t.motion.quick());
    Some(
        el().key("password-ask-place")
            .absolute((x + w - WIDE - 12.0).max(x), y + 12.0)
            .w(WIDE)
            .child(card),
    )
}

pub(super) fn scene(s: &mut State) {
    crate::parts::tools::scene_page(s, 77);
    if let Some(tab) = s.browser.active_tab_id() {
        s.parts.passwords.ask = Some(Ask {
            tab,
            origin: "https://shop.example".into(),
            user: TextEdit::new("robin@post.example".to_string()),
            password: Secret::new("an example only".into()),
            shown: false,
            replaces: false,
        });
    }
}
