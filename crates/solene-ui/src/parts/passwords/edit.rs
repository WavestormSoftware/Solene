//! The dialog to add or change a login by hand.

use rune::{El, KeyEvent, TextEdit, Tx, col, el, row};
use solene_core::SearchConfig;
use solene_services::omnibox::{Intent, classify};
use solene_services::password::{PasswordOptions, generate, strength};

use super::{Login, keep};
use crate::icons;
use crate::keyring::Secret;
use crate::state::{Notice, State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, IconButton, MEDIUM, REGULAR, Tone, size, sp};

#[derive(Default)]
pub(super) struct Form {
    open: bool,
    old: Option<Login>,
    pub(super) site: TextEdit,
    pub(super) user: TextEdit,
    pub(super) password: TextEdit,
    shown: bool,
}

pub(super) fn add(s: &mut State, tx: &mut Tx) {
    s.parts.passwords.form = Form {
        open: true,
        ..Form::default()
    };
    tx.focus("login-site", true);
    tx.motion(s.motion().standard());
}

pub(super) fn change(s: &mut State, login: Login, secret: &Secret) {
    s.parts.passwords.form = Form {
        open: true,
        site: TextEdit::new(login.origin.clone()),
        user: TextEdit::new(login.user.clone()),
        password: TextEdit::new(secret.expose().to_string()),
        old: Some(login),
        shown: false,
    };
}

/// The origin of what was typed: `shop.example` is `https://shop.example`.
pub(super) fn origin(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let whole = if typed.contains("://") {
        typed.to_string()
    } else {
        // As the address bar has it: this machine and plain numbers are on http.
        match classify(typed, &SearchConfig::default()) {
            Intent::Navigate(url) if url.starts_with("http://") => url,
            _ => format!("https://{typed}"),
        }
    };
    let (scheme, rest) = whole.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let good = !authority.is_empty()
        && !authority.contains(char::is_whitespace)
        && !host_of_url(&whole).is_empty();
    if !good || !(scheme == "https" || scheme == "http") {
        return None;
    }
    let authority = authority.to_lowercase();
    let usual = if scheme == "https" { ":443" } else { ":80" };
    let authority = authority.strip_suffix(usual).unwrap_or(&authority);
    Some(format!("{scheme}://{authority}"))
}

fn close(s: &mut State, tx: &mut Tx) {
    // Not one moment longer than needed.
    s.parts.passwords.form = Form::default();
    tx.motion(s.motion().standard());
}

fn save(s: &mut State, tx: &mut Tx) {
    let form = &s.parts.passwords.form;
    let Some(origin) = origin(&form.site.text).filter(|_| !form.password.text.is_empty()) else {
        return;
    };
    let login = Login {
        origin,
        user: form.user.text.trim().to_string(),
    };
    let secret = Secret::new(form.password.text.clone());
    let old = form.old.clone();
    close(s, tx);
    keep(s, login, old, secret, |s, answer| {
        if let Err(error) = answer {
            s.notify(
                Notice::new(format!("The password was not saved. {error}"))
                    .icon(&icons::CIRCLE_ALERT),
            );
        }
    });
}

pub(super) fn dialog(s: &State, t: &ThemeTokens) -> Option<El> {
    let form = &s.parts.passwords.form;
    if !form.open {
        return None;
    }
    let keys = |s: &mut State, event: &KeyEvent, tx: &mut Tx| {
        let enter = ui::is_enter(event);
        if enter {
            save(s, tx);
        }
        enter
    };
    let named = |name: &str, control: El| {
        col()
            .w_full()
            .gap(sp(t, 6.0))
            .child(ui::words(t, name, size::SMALL, MEDIUM, t.text_secondary).a11y_hidden())
            .child(control)
    };
    let known = origin(&form.site.text);
    let wrong = !form.site.text.trim().is_empty() && known.is_none();
    let site = Field::new("login-site", "Site", &form.site)
        .hint("shop.example")
        .error(wrong.then_some("This is no address of a site"))
        .build(t, |s| &mut s.parts.passwords.form.site, |_, _| {}, keys);
    let user = Field::new("login-user", "User name", &form.user).build(
        t,
        |s| &mut s.parts.passwords.form.user,
        |_, _| {},
        keys,
    );
    let mut password = Field::new("login-password", "Password", &form.password);
    if !form.shown {
        password = password.secret();
    }
    let (eye, eye_name) = if form.shown {
        (&icons::EYE_OFF, "Hide password")
    } else {
        (&icons::EYE, "Show password")
    };
    let tools = row()
        .child(
            IconButton::new("login-eye", eye_name, eye)
                .small()
                .build(t, |s, _| {
                    s.parts.passwords.form.shown = !s.parts.passwords.form.shown;
                }),
        )
        .child(
            IconButton::new(
                "login-generate",
                "Make a strong password",
                &icons::REFRESH_CW,
            )
            .small()
            .build(t, |s, _| {
                if let Ok(fresh) = generate(PasswordOptions::default()) {
                    s.parts.passwords.form.password = TextEdit::new(fresh);
                    s.parts.passwords.form.shown = true;
                }
            }),
        );
    let password = password.build_trail(
        t,
        tools,
        |s| &mut s.parts.passwords.form.password,
        |_, _| {},
        keys,
    );
    let mut body = col()
        .w_full()
        .gap(sp(t, 14.0))
        .child(named("Site", site))
        .child(named("User name", user))
        .child(named("Password", password));
    if !form.password.text.is_empty() {
        body = body.child(meter(t, &form.password.text, &form.user.text));
    }
    let title = if form.old.is_some() {
        "Edit password"
    } else {
        "Add password"
    };
    let ready = known.is_some() && !form.password.text.is_empty();
    let cancel = ui::button(t, "login-cancel", "Cancel", Tone::Quiet, close);
    let go = ui::button_if(t, "login-save", "Save", Tone::Primary, ready, save);
    Some(ui::dialog(
        t,
        "login-edit",
        title,
        400.0,
        body,
        [cancel, go],
        close,
    ))
}

fn meter(t: &ThemeTokens, password: &str, user: &str) -> El {
    let strong = strength(password, &[user]);
    let score = strong.score.min(4);
    let name = ["Very weak", "Weak", "Fair", "Strong", "Very strong"][usize::from(score)];
    let text = match strong.advice.filter(|_| score < 3) {
        Some(advice) => format!("{name}. {advice}"),
        None => name.to_string(),
    };
    let ink = if score < 2 {
        t.danger
    } else {
        t.text_secondary
    };
    let mut bars = row().w_full().gap(4.0);
    for at in 0..4 {
        let fill = if at < score.max(1) {
            ink
        } else {
            t.text.alpha(0.14)
        };
        bars = bars.child(el().grow(1.0).h(3.0).radius(ui::radius(t, 1.5)).fill(fill));
    }
    col()
        .w_full()
        .gap(sp(t, 6.0))
        .child(bars.a11y_hidden())
        .child(ui::words(t, text, size::SMALL, REGULAR, ink).wrap())
}

pub(super) fn scene(s: &mut State) {
    s.parts.passwords.form = Form {
        open: true,
        old: None,
        site: TextEdit::new("shop.example".to_string()),
        user: TextEdit::new("robin@post.example".to_string()),
        password: TextEdit::new("summer2027".to_string()),
        shown: true,
    };
}

#[cfg(test)]
mod tests {
    use super::origin;

    #[test]
    fn a_site_becomes_its_origin() {
        for (typed, wanted) in [
            ("shop.example", "https://shop.example"),
            ("HTTPS://Shop.Example:443/login?x", "https://shop.example"),
            ("http://localhost:3000/", "http://localhost:3000"),
            ("localhost:3000", "http://localhost:3000"),
            ("127.0.0.1:8123", "http://127.0.0.1:8123"),
            ("nas", "https://nas"),
        ] {
            assert_eq!(origin(typed).as_deref(), Some(wanted));
        }
        for bad in ["", "two words", "file:///etc/passwd", "javascript://x"] {
            assert_eq!(origin(bad), None, "{bad}");
        }
    }
}
