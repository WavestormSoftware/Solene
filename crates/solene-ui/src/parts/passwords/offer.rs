//! The list under a login field of a page. The page keeps the keyboard, and
//! learns nothing before one is chosen.

use rune::{Align, Color, El, Key, KeyEvent, Side, Transition, Tx, col, row};
use solene_engine::{EngineCommand, LoginField};
use solene_services::password::{PasswordOptions, generate};

use super::{Login, known, load, password_of};
use crate::icons;
use crate::shell::on;
use crate::state::{Notice, State, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, size, sp};

const MOST: usize = 6;

#[derive(Default)]
pub(super) struct Ui {
    /// The user closed it for this field.
    closed: bool,
    chosen: Option<usize>,
    /// A strong password for a field that wants a new one.
    fresh: Option<String>,
}

pub(super) fn focused(s: &mut State, field: &LoginField) -> bool {
    s.parts.passwords.offer = Ui::default();
    if !s.handles_passwords("passwords.fill") {
        return false;
    }
    if field.is_new_password && !s.private_window {
        s.parts.passwords.offer.fresh = generate(PasswordOptions::default()).ok();
    }
    load(s);
    true
}

pub(super) fn close(s: &mut State) {
    s.parts.passwords.offer.closed = true;
}

/// The field in front, when there is something to offer for it.
fn field(s: &State) -> Option<&LoginField> {
    let ui = &s.parts.passwords.offer;
    if ui.closed || !s.handles_passwords("passwords.fill") {
        return None;
    }
    s.page(s.active_view()?)?.login_field.as_ref()
}

fn logins(s: &State, field: &LoginField) -> Vec<Login> {
    // The exact origin: a name on http is no reason to fill in on https, and
    // the other way round would give it away.
    known(s)
        .iter()
        .filter(|login| login.origin == field.origin)
        .take(MOST)
        .cloned()
        .collect()
}

fn fill(s: &mut State, field: LoginField, username: String, password: String) {
    close(s);
    s.request(
        |request_id| EngineCommand::FillLogin {
            request_id,
            view_id: field.view_id,
            document: field.document,
            origin: field.origin,
            username,
            password,
        },
        |s, result| {
            if result.is_err() {
                s.notify(Notice::new("The page changed, so nothing was filled in"));
            }
        },
    );
}

fn choose(s: &mut State, login: &Login) {
    let Some(field) = field(s).cloned() else {
        return;
    };
    let user = login.user.clone();
    password_of(s, login, move |s, answer| match answer {
        Ok(Some(secret)) => fill(s, field, user, secret.expose().to_string()),
        Ok(None) => s.notify(Notice::new("This password is no longer in your keyring")),
        Err(error) => s.notify(Notice::new(error.to_string()).icon(&icons::CIRCLE_ALERT)),
    });
}

fn choose_fresh(s: &mut State) {
    let fresh = s.parts.passwords.offer.fresh.clone();
    if let Some((field, fresh)) = field(s).cloned().zip(fresh) {
        fill(s, field, String::new(), fresh);
    }
}

/// Keys that the page would get. Down goes into the list, Escape closes it.
pub(crate) fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let plain = !event.mods.ctrl && !event.mods.alt && !event.mods.shift && !event.mods.cmd;
    let Some(field) = field(s).filter(|_| plain) else {
        return false;
    };
    let logins = logins(s, field);
    let count = logins.len() + usize::from(s.parts.passwords.offer.fresh.is_some());
    if count == 0 {
        return false;
    }
    let ui = &mut s.parts.passwords.offer;
    match (&event.key, ui.chosen) {
        (Key::Down, None) => ui.chosen = Some(0),
        (Key::Down, Some(at)) => ui.chosen = Some((at + 1) % count),
        (Key::Up, Some(0)) => ui.chosen = None,
        (Key::Up, Some(at)) => ui.chosen = Some(at - 1),
        (Key::Enter, Some(at)) => match logins.get(at) {
            Some(login) => choose(s, login),
            None => choose_fresh(s),
        },
        (Key::Escape, _) => ui.closed = true,
        _ => return false,
    }
    tx.motion(s.motion().quick());
    true
}

fn line(
    t: &ThemeTokens,
    key: String,
    name: &str,
    note: &str,
    icon: &'static rune::Icon,
    chosen: bool,
    pick: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let base = row()
        .key(key)
        .role("option")
        .label(format!("{name}, {note}"))
        .a11y_selected(chosen)
        .w_full()
        .h(sp(t, 44.0))
        .px(sp(t, 10.0))
        .gap(sp(t, 12.0))
        .center_y()
        .focusable(false)
        .on_press(on(pick));
    let rest = if chosen {
        t.control_pressed
    } else {
        Color::TRANSPARENT
    };
    ui::pressable(t, ui::rounded(t, base, ui::item_radius(t)), rest, true)
        .focusable(false)
        .child(ui::glyph(icon, ui::ICON, t.text_secondary))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    ui::plain(t, name, size::BODY, MEDIUM, t.text)
                        .truncate()
                        .a11y_hidden(),
                )
                .child(
                    ui::plain(t, note, size::SMALL, REGULAR, t.text_muted)
                        .truncate()
                        .a11y_hidden(),
                ),
        )
}

pub(super) fn view(s: &State, t: &ThemeTokens) -> Option<El> {
    let field = field(s)?;
    let logins = logins(s, field);
    let ui_state = &s.parts.passwords.offer;
    if logins.is_empty() && ui_state.fresh.is_none() {
        return None;
    }
    let mut list = col().w(sp(t, 280.0)).padding(sp(t, ui::POPOVER_PAD));
    for (at, login) in logins.iter().enumerate() {
        let name = if login.user.is_empty() {
            "No user name"
        } else {
            &login.user
        };
        let pick = login.clone();
        list = list.child(line(
            t,
            format!("login-offer-{at}"),
            name,
            "Saved password",
            &icons::KEY_ROUND,
            ui_state.chosen == Some(at),
            move |s, _| choose(s, &pick),
        ));
    }
    if let Some(fresh) = &ui_state.fresh {
        list = list.child(line(
            t,
            "login-offer-new".into(),
            "Use a strong password",
            fresh,
            &icons::SHIELD_CHECK,
            ui_state.chosen == Some(logins.len()),
            |s, _| choose_fresh(s),
        ));
    }
    let list = list.child(ui::rule(t)).child(
        ui::button(
            t,
            "login-offer-manage",
            "Manage passwords",
            ui::Tone::Quiet,
            |s, tx| {
                close(s);
                run_action(s, "passwords.open", None, tx);
            },
        )
        .focusable(false),
    );
    let [x, y, ..] = s.page_rect(field.view_id)?;
    let at = [x + field.x, y + field.y, field.width, field.height];
    Some(
        ui::popover(t, "login-offer", list)
            .role("listbox")
            .label("Saved passwords")
            .anchored_rect_fit(at, Side::Bottom, Align::Start, 6.0)
            .transition(Transition::opacity())
            .transition_motion(t.motion.quick(), t.motion.quick()),
    )
}

pub(super) fn scene(s: &mut State) {
    let view = solene_core::ViewId::new(77);
    crate::parts::tools::scene_page(s, 77);
    s.parts.passwords.known = super::Known::Here(vec![
        Login {
            origin: "https://shop.example".into(),
            user: "robin@post.example".into(),
        },
        Login {
            origin: "https://shop.example".into(),
            user: "team-account".into(),
        },
    ]);
    s.page_mut(view).login_field = Some(LoginField {
        view_id: view,
        document: String::new(),
        origin: "https://shop.example".into(),
        x: 60.0,
        y: 90.0,
        width: 240.0,
        height: 32.0,
        is_password: false,
        is_new_password: false,
        by_user: true,
    });
    s.parts.passwords.offer.fresh = Some("mV7#qLw2-tR9xKz4pB!d".into());
}
