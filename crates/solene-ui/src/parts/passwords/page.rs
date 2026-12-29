//! `solene://passwords`.

use std::path::PathBuf;

use rune::{
    Align, ClipboardContent, Color, El, HasPopup, Key, ScrollSpec, Side, TextEdit, Tx, col, row,
};

use super::{Known, Login, csv, edit, known, load, password_of, reload};
use crate::icons;
use crate::keyring::Secret;
use crate::shell::{answer, on, on1};
use crate::state::{Notice, State, host_of_url, read_regular_file_limited};
use crate::theme::ThemeTokens;
use crate::ui::{
    self, Field, IconButton, Item, MEDIUM, Mark, Menu, REGULAR, STRONG, Tone, size, sp,
};

const MOST_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Ui {
    find: TextEdit,
    open: bool,
    /// The one password on the screen.
    shown: Option<(Login, Secret)>,
    /// Copied text that waits for a transaction.
    copy: Option<Secret>,
}

#[cfg(test)]
impl Ui {
    pub(super) fn shows(&self, password: &str) -> bool {
        let shown = self.shown.as_ref();
        shown.is_some_and(|(_, secret)| secret.expose() == password)
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let open = s
        .browser
        .active_tab()
        .is_some_and(|tab| tab.url.starts_with("solene://passwords"));
    if let Some(secret) = s.parts.passwords.page.copy.take() {
        tx.copy_rich(ClipboardContent::new(secret.expose().to_string()));
        s.notify(Notice::new("Password copied").icon(&icons::COPY));
    }
    let was = std::mem::replace(&mut s.parts.passwords.page.open, open);
    if open && !was {
        load(s);
    } else if was && !open {
        s.parts.passwords.page.shown = None;
    }
    open != was
}

fn failed(s: &mut State, error: crate::keyring::KeyringError) {
    s.notify(Notice::new(error.to_string()).icon(&icons::CIRCLE_ALERT));
}

fn reveal(s: &mut State, login: &Login) {
    let is_shown = |(one, _): &(Login, Secret)| one == login;
    if s.parts.passwords.page.shown.as_ref().is_some_and(is_shown) {
        s.parts.passwords.page.shown = None;
        return;
    }
    let who = login.clone();
    password_of(s, login, move |s, answer| match answer {
        Ok(secret) => s.parts.passwords.page.shown = secret.map(|secret| (who, secret)),
        Err(error) => failed(s, error),
    });
}

fn copy(s: &mut State, login: &Login) {
    password_of(s, login, |s, answer| match answer {
        Ok(secret) => s.parts.passwords.page.copy = secret,
        Err(error) => failed(s, error),
    });
}

fn remove(s: &mut State, login: &Login) {
    let (who, again) = (login.clone(), login.clone());
    let wanted = login.attributes();
    s.with_keyring(
        move |keyring| {
            let secret = keyring.get(&wanted)?;
            keyring.delete(&wanted)?;
            Ok(secret)
        },
        move |s, answer| {
            reload(s);
            let secret = match answer {
                Ok(secret) => secret,
                Err(error) => return failed(s, error),
            };
            let host = host_of_url(&who.origin);
            let mut notice =
                Notice::new(format!("Password for {host} removed")).icon(&icons::TRASH_2);
            if let Some(secret) = secret {
                notice = notice.action("Undo", move |s, _| {
                    super::keep(s, again.clone(), None, secret.clone(), |s, answer| {
                        if let Err(error) = answer {
                            failed(s, error);
                        }
                    });
                });
            }
            s.notify(notice);
        },
    );
}

fn line(s: &State, t: &ThemeTokens, at: usize, login: &Login) -> El {
    let host = host_of_url(&login.origin);
    let site = login
        .origin
        .strip_prefix("https://")
        .unwrap_or(&login.origin)
        .to_string();
    let key = format!("login-{at}");
    let picture = match s.site_icon(&login.origin) {
        Some(icon) => ui::favicon(t, Mark::Picture(&icon), 20.0),
        None => ui::favicon(
            t,
            Mark::Letter {
                title: &host,
                host: &host,
            },
            20.0,
        ),
    };
    let shown = s
        .parts
        .passwords
        .page
        .shown
        .as_ref()
        .filter(|(one, _)| one == login);
    let (eye, eye_name) = if shown.is_some() {
        (&icons::EYE_OFF, "Hide")
    } else {
        (&icons::EYE, "Show")
    };
    let user = if login.user.is_empty() {
        "No user name".to_string()
    } else {
        login.user.clone()
    };
    let secret = match shown {
        Some((_, secret)) => ui::plain(t, secret.expose(), size::BODY, REGULAR, t.text),
        None => ui::plain(t, "\u{2022}".repeat(8), size::BODY, REGULAR, t.text_muted),
    };
    let text = |value: String, ink| ui::plain(t, value, size::BODY, REGULAR, ink).truncate();
    let menu_id = format!("{key}-menu");
    let open = s.popover.as_deref() == Some(menu_id.as_str());
    let toggle = menu_id.clone();
    let mut dots = IconButton::new(
        menu_id.clone(),
        format!("More for {site}"),
        &icons::ELLIPSIS,
    )
    .small()
    .color(t.text_secondary)
    .active(open)
    .build(t, move |s, tx| s.toggle_popover(&toggle, tx))
    .has_popup(HasPopup::Menu)
    .expanded(open);
    if open {
        dots = dots.portal(
            ui::ROOT,
            menu(t, &key, login)
                .anchored_fit(menu_id.clone(), Side::Bottom, Align::End, 4.0)
                .origin(1.0, 0.0)
                .modal_tx(true, on(|s: &mut State, tx: &mut Tx| s.close_popover(tx))),
        );
    }
    let (seen, copied) = (login.clone(), login.clone());
    let base = row()
        .key(key.clone())
        .role("group")
        .label(format!("{site}, {user}"))
        .w_full()
        .h(sp(t, 48.0))
        .px(sp(t, 10.0))
        .gap(sp(t, 12.0))
        .center_y()
        .hover(t.control_hover)
        .on_secondary_press(on1(
            move |s: &mut State, _: rune::PointerPress, tx: &mut Tx| {
                s.toggle_popover(&menu_id, tx);
            },
        ));
    ui::rounded(t, base, t.radius_button)
        .child(picture)
        .child(
            row()
                .grow(1.2)
                .flex_basis(0.0)
                .min_w(0.0)
                .child(ui::plain(t, site.clone(), size::BODY, MEDIUM, t.text).truncate()),
        )
        .child(
            row()
                .grow(1.2)
                .flex_basis(0.0)
                .min_w(0.0)
                .child(text(user, t.text_secondary)),
        )
        .child(
            row()
                .grow(1.0)
                .flex_basis(0.0)
                .min_w(0.0)
                .child(secret.truncate()),
        )
        .child(
            row()
                .gap(2.0)
                .child(
                    IconButton::new(
                        format!("{key}-eye"),
                        format!("{eye_name} password for {site}"),
                        eye,
                    )
                    .small()
                    .color(t.text_secondary)
                    .build(t, move |s, _| reveal(s, &seen)),
                )
                .child(
                    IconButton::new(
                        format!("{key}-copy"),
                        format!("Copy password for {site}"),
                        &icons::COPY,
                    )
                    .small()
                    .color(t.text_secondary)
                    .build(t, move |s, _| copy(s, &copied)),
                )
                .child(dots),
        )
}

fn menu(t: &ThemeTokens, key: &str, login: &Login) -> El {
    let (site, user, edited, gone) = (
        login.origin.clone(),
        login.user.clone(),
        login.clone(),
        login.clone(),
    );
    Menu::new(t, format!("{key}-menu-list"))
        .width(216.0)
        .item(
            Item::new(format!("{key}-open"), "Open site").icon(&icons::EXTERNAL_LINK),
            move |s, tx| {
                s.close_popover(tx);
                s.open_url_in_new_tab(&site);
            },
        )
        .item(
            Item::new(format!("{key}-user"), "Copy user name")
                .icon(&icons::PERSON)
                .enabled(!user.is_empty()),
            move |s, tx| {
                s.close_popover(tx);
                tx.copy_rich(ClipboardContent::new(user.clone()));
                s.notify(Notice::new("User name copied").icon(&icons::COPY));
            },
        )
        .item(
            Item::new(format!("{key}-edit"), "Edit").icon(&icons::PENCIL),
            move |s, tx| {
                s.close_popover(tx);
                let who = edited.clone();
                password_of(s, &edited, move |s, answer| match answer {
                    Ok(Some(secret)) => edit::change(s, who, &secret),
                    Ok(None) => reload(s),
                    Err(error) => failed(s, error),
                });
            },
        )
        .line()
        .item(
            Item::new(format!("{key}-remove"), "Remove")
                .icon(&icons::TRASH_2)
                .danger(),
            move |s, tx| {
                s.close_popover(tx);
                remove(s, &gone);
            },
        )
        .build()
}

pub(super) fn import_file(s: &mut State, path: PathBuf) {
    s.with_keyring(
        move |keyring| {
            let Some(rows) = read_regular_file_limited(&path, MOST_BYTES)
                .ok()
                .and_then(|text| csv::read(&text))
            else {
                return Ok(None);
            };
            let mut done = 0;
            for row in rows {
                let login = Login {
                    origin: row.origin,
                    user: row.user,
                };
                // What is there already is newer than an export.
                if keyring.get(&login.attributes())?.is_none() {
                    keyring.set(
                        &login.label(),
                        &login.attributes(),
                        &Secret::new(row.password),
                    )?;
                    done += 1;
                }
            }
            Ok(Some(done))
        },
        |s, answer| {
            reload(s);
            s.notify(match answer {
                Ok(Some(1)) => {
                    Notice::new("Imported 1 password. Delete the file, everybody can read it.")
                }
                Ok(Some(count)) => Notice::new(format!(
                    "Imported {count} passwords. Delete the file, everybody can read it."
                )),
                Ok(None) => Notice::new("This is no file with passwords"),
                Err(error) => Notice::new(error.to_string()).icon(&icons::CIRCLE_ALERT),
            });
        },
    );
}

fn choose_file(_: &mut State, tx: &mut Tx) {
    let options = rune::FileDialogOptions {
        title: "Choose a file with passwords".into(),
        ..Default::default()
    }
    .filter("CSV", &["csv"]);
    tx.open_file(
        options,
        answer(
            |s: &mut State, chosen: rune::FileDialogResult, _: &mut Tx| match chosen {
                Ok(Some(path)) => import_file(s, path),
                Ok(None) => {}
                Err(_) => s.notify(Notice::new("The file window could not be opened")),
            },
        ),
    );
}

pub(super) fn page(s: &State, t: &ThemeTokens) -> El {
    let ui_state = &s.parts.passwords;
    let here = matches!(ui_state.known, Known::Here(_));
    let mut head = row().w_full().gap(sp(t, 8.0)).center_y().child(
        ui::words(t, "Passwords", size::TITLE, STRONG, t.text)
            .role("heading")
            .grow(1.0),
    );
    if here {
        head = head
            .child(ui::button(
                t,
                "passwords-import",
                "Import",
                Tone::Quiet,
                choose_file,
            ))
            .child(ui::button(
                t,
                "passwords-add",
                "Add",
                Tone::Normal,
                edit::add,
            ));
    }
    let mut body = col()
        .w_full()
        .max_w(sp(t, 760.0))
        .px(sp(t, 24.0))
        .py(sp(t, 32.0))
        .gap(sp(t, 16.0))
        .child(head);
    let all = known(s);
    let query = ui_state.page.find.text.trim().to_lowercase();
    let found: Vec<(usize, &Login)> = all
        .iter()
        .enumerate()
        .filter(|(_, login)| {
            query.is_empty()
                || login.origin.contains(&query)
                || login.user.to_lowercase().contains(&query)
        })
        .collect();
    let empty = |title: &str, note: &str, action: Option<El>| {
        ui::empty_state(t, &icons::KEY_ROUND, title, note, action)
    };
    body = match &ui_state.known {
        Known::Unasked | Known::Asked => body.child(empty(
            "Waiting for your keyring",
            "Your desktop may ask you to unlock it.",
            None,
        )),
        Known::Failed(error) => body.child(empty(
            &error.to_string(),
            "Solene keeps passwords only in the keyring of your desktop, such as GNOME Keyring, KWallet or KeePassXC.",
            Some(ui::button(t, "passwords-again", "Try again", Tone::Normal, |s, _| load(s))),
        )),
        Known::Here(_) if all.is_empty() => body.child(empty(
            "No passwords yet",
            "Solene offers to save them when you log in.",
            None,
        )),
        Known::Here(_) => {
            let find = ui::search_field(
                t,
                Field::new("passwords-find", "Search passwords", &ui_state.page.find)
                    .hint("Search passwords"),
                |s| &mut s.parts.passwords.page.find,
                |_, _| {},
                |s, event, _| {
                    let find = &mut s.parts.passwords.page.find;
                    let clear = event.key == Key::Escape && !find.text.is_empty();
                    if clear {
                        find.clear();
                    }
                    clear
                },
            );
            let body = body.child(find);
            if found.is_empty() {
                body.child(empty("Nothing found", "Try a part of the site or the name.", None))
            } else {
                let rows = found.into_iter().map(|(at, login)| line(s, t, at, login));
                body.child(col().w_full().fill(Color::TRANSPARENT).children(rows))
            }
        }
    };
    col()
        .key("passwords-page")
        .role("main")
        .label("Passwords")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}

pub(super) fn scene_empty(s: &mut State) {
    crate::state::reset_browser(s);
    let tab = s.browser.new_tab("solene://passwords", "Passwords");
    s.browser.active_tab = Some(tab);
    s.browser.finish_load(tab, None, None);
    s.address_focused = false;
    s.parts.passwords.page.open = true;
    s.parts.passwords.known = Known::Here(Vec::new());
}

pub(super) fn scene(s: &mut State) {
    scene_empty(s);
    let login = |origin: &str, user: &str| Login {
        origin: origin.into(),
        user: user.into(),
    };
    s.parts.passwords.known = Known::Here(vec![
        login("http://localhost:3000", "admin"),
        login("https://forum.example", "robin"),
        login("https://shop.example", "robin@post.example"),
        login("https://shop.example", "team-account"),
        login("https://travel.with-a-long-name.example", ""),
    ]);
}
