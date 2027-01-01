//! What opens under the lock. Every line is a fact the engine confirmed or a
//! choice you can change here.

use rune::{Color, Cx, El, Icon, ScrollSpec, Tx, col, row};
use solene_core::ViewId;
use solene_engine::{ConnectionInfo, ConnectionState, PermissionKind, PermissionSetting};
use solene_services::filenames::size_text;
use solene_services::omnibox::UrlWarning;
use solene_services::sun::{Zone, date_text};

use super::facts::{Clearing, Connection, Facts, connection, warning};
use super::names::{is_web, site_name};
use crate::icons;
use crate::parts::{page, privacy, tools};
use crate::shell::{Shell, on};
use crate::state::{State, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, MEDIUM, REGULAR, STRONG, Tone, size, sp};

const WIDTH: f32 = 348.0;
const KINDS: [PermissionKind; 4] = [
    PermissionKind::Camera,
    PermissionKind::Microphone,
    PermissionKind::Geolocation,
    PermissionKind::Notifications,
];

/// A surface without a place of its own: the toolbar hangs it under the lock.
/// `None` for pages that are not a site.
pub(crate) fn panel(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> Option<El> {
    let tab = s.browser.active_tab()?;
    if !is_web(&tab.url) {
        return None;
    }
    let url = tab.url.as_str();
    let mut body = col()
        .w(sp(t, WIDTH))
        .padding(sp(t, ui::POPOVER_PAD))
        .child(head(s, t, url));
    if let Some(view) = tab.shown_view() {
        let none = Facts::default();
        let facts = s.site_facts(view).unwrap_or(&none);
        if s.parts.site.certificate
            && let Some(info) = &facts.info
        {
            body = body.child(certificate(t, &info.connection));
        }
        body = body.child(line(t));
        // A private tab beside normal ones would leave a trace of the site.
        if !tab.private || s.private_window {
            body = body.child(switches(s, t, view, url));
        }
        body = body
            .child(permissions(s, t, view, facts))
            .child(line(t))
            .child(zoom(s, t))
            .child(data(t, view, facts));
        if facts.reload {
            body = body.child(reload(t));
        }
    }
    Some(
        ui::popover(t, "site-panel", body)
            .role("dialog")
            .label(format!("About {}", site_name(url)))
            .max_h((cx.window_size().1 - crate::state::TOOLBAR_HEIGHT - 16.0).max(160.0))
            .scroll(ScrollSpec::default()),
    )
}

fn line(t: &ThemeTokens) -> El {
    row()
        .w_full()
        .px(sp(t, 10.0))
        .py(sp(t, 6.0))
        .child(ui::rule(t))
}

/// One line: icon, words, and a control at the end.
fn entry(t: &ThemeTokens, icon: &'static Icon, name: &str, note: &str, control: El) -> El {
    let mut copy =
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(1.0)
            .child(ui::words(t, name, size::BODY, REGULAR, t.text));
    if !note.is_empty() {
        copy = copy.child(ui::words(t, note, size::SMALL, REGULAR, t.text_muted).wrap());
    }
    row()
        .w_full()
        .min_h(sp(t, 38.0))
        .px(sp(t, 10.0))
        .py(sp(t, 4.0))
        .gap(sp(t, 12.0))
        .center_y()
        .child(ui::glyph(icon, 16.0, t.text_secondary))
        .child(copy)
        .child(control)
}

fn head(s: &State, t: &ThemeTokens, url: &str) -> El {
    let (icon, title, note, color): (_, _, _, Color) = match connection(s) {
        Connection::Secure => (
            &icons::LOCK,
            "Secure connection",
            "Others can't read or change this page.",
            t.text,
        ),
        Connection::NotSecure => (
            &icons::LOCK_OPEN,
            "Not secure",
            "Others can read and change this page.",
            t.danger,
        ),
        Connection::Internal => (
            &icons::MONITOR,
            "On your own network",
            "This page comes from this computer or one nearby.",
            t.text_secondary,
        ),
        Connection::Unknown => (
            &icons::INFO,
            "Connection not checked",
            "Reload the page to check it.",
            t.text_secondary,
        ),
    };
    let certificate = s
        .active_view()
        .and_then(|view| s.site_facts(view)?.info.as_ref())
        .is_some_and(|info| !info.connection.issuer.is_empty());
    let open = s.parts.site.certificate;
    let mut state = row()
        .w_full()
        .gap(sp(t, 12.0))
        .center_y()
        .child(ui::glyph(icon, 16.0, color))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(ui::words(t, title, size::BODY, MEDIUM, color))
                .child(ui::words(t, note, size::SMALL, REGULAR, t.text_muted).wrap()),
        );
    if certificate {
        let icon = if open {
            &icons::CHEVRON_UP
        } else {
            &icons::CHEVRON_DOWN
        };
        state = state.child(
            IconButton::new("site-certificate", "Certificate", icon)
                .small()
                .build(t, |s, tx| {
                    s.parts.site.certificate ^= true;
                    tx.motion(s.motion().standard());
                })
                .expanded(open),
        );
    }
    let mut head = col()
        .w_full()
        .px(sp(t, 10.0))
        .pt(sp(t, 8.0))
        .pb(sp(t, 4.0))
        .gap(sp(t, 12.0))
        .child(
            ui::plain(t, site_name(url), size::LARGE, STRONG, t.text)
                .truncate_head()
                .role("heading"),
        );
    let careful = match warning(url) {
        Some(UrlWarning::Lookalike) => {
            Some("The letters in this address may imitate another site.")
        }
        Some(UrlWarning::UserInfo) => {
            Some("This address carries a user name. Check that the site is the one you want.")
        }
        _ => None,
    };
    if let Some(careful) = careful {
        head = head.child(ui::words(t, careful, size::SMALL, MEDIUM, t.danger).wrap());
    }
    head.child(state)
}

fn certificate(t: &ThemeTokens, info: &ConnectionInfo) -> El {
    let zone = Zone::system();
    let now = solene_store::now() / 1000;
    let until = if info.valid_until_unix > 0 {
        date_text(info.valid_until_unix, now, &zone)
    } else {
        Default::default()
    };
    let refused = if info.state == ConnectionState::BadCertificate {
        info.problem.clone()
    } else {
        String::new()
    };
    let facts = [
        ("Problem", refused),
        ("Issued to", info.subject.clone()),
        ("Issued by", info.issuer.clone()),
        ("Valid until", until),
        ("Encryption", info.protocol.clone()),
    ];
    let mut rows = col()
        .w_full()
        .pl(sp(t, 38.0))
        .pr(sp(t, 10.0))
        .py(sp(t, 4.0))
        .gap(4.0);
    for (name, value) in facts {
        if value.is_empty() {
            continue;
        }
        rows = rows.child(
            row()
                .w_full()
                .gap(sp(t, 8.0))
                .child(ui::words(t, name, size::SMALL, REGULAR, t.text_muted).w(sp(t, 92.0)))
                .child(
                    // Chosen by whoever made the certificate.
                    ui::plain(
                        t,
                        super::names::clean_text(&value, 160),
                        size::SMALL,
                        MEDIUM,
                        t.text_secondary,
                    )
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
                ),
        );
    }
    rows.transition(rune::Transition::opacity())
}

fn switches(s: &State, t: &ThemeTokens, view: ViewId, url: &str) -> El {
    let blocked = s.page(view).map_or(0, |page| page.blocked);
    let mut rows = col().w_full();
    if privacy::blocks_ads(s) {
        let blocks = privacy::blocking_for_site(s, url);
        let note = match (blocks, blocked) {
            (false, _) => "Off on this site".to_string(),
            (true, 0) => "Nothing blocked on this page".to_string(),
            (true, 1) => "1 request blocked on this page".to_string(),
            (true, many) => format!("{many} requests blocked on this page"),
        };
        let icon = if blocks {
            &icons::SHIELD_CHECK
        } else {
            &icons::SHIELD_OFF
        };
        let name = "Block ads and trackers";
        rows = rows.child(entry(
            t,
            icon,
            name,
            &note,
            choice(t, "site-blocking", name, blocks, |s, view, on| {
                if let Some(url) = s.view_url(view).map(str::to_string) {
                    privacy::set_blocking_for_site(s, &url, on);
                }
                s.site_facts_mut(view).reload = true;
            }),
        ));
    }
    let scripts = privacy::scripts_for_site(s, url);
    rows = rows.child(entry(
        t,
        &icons::FILE_CODE_2,
        "JavaScript",
        if scripts {
            ""
        } else {
            "Many pages need it to work"
        },
        choice(t, "site-scripts", "JavaScript", scripts, |s, view, on| {
            if let Some(url) = s.view_url(view).map(str::to_string) {
                privacy::set_scripts_for_site(s, &url, on);
            }
            s.site_facts_mut(view).reload = true;
        }),
    ));
    let dark = tools::darkens(s, url);
    rows = rows.child(entry(
        t,
        &icons::CONTRAST,
        "Dark colors",
        "",
        choice(t, "site-dark", "Dark colors", dark, |s, _, _| {
            tools::darken(s)
        }),
    ));
    if page::colors::offered(s) {
        let lends = page::colors::lends(s, url);
        rows = rows.child(entry(
            t,
            &icons::PALETTE,
            "Color the window",
            "",
            choice(
                t,
                "site-colors",
                "Color the window",
                lends,
                |s, view, on| {
                    if let Some(url) = s.view_url(view).map(str::to_string) {
                        page::colors::lend(s, &url, on);
                    }
                },
            ),
        ));
    }
    let sound = s.store.sites().get(url, &solene_store::sites::MUTED) != Some(true);
    let volume = if sound {
        &icons::VOLUME_2
    } else {
        &icons::VOLUME_X
    };
    rows.child(entry(
        t,
        &icons::APP_WINDOW,
        "Pop-ups without a click",
        "",
        choice(
            t,
            "site-popups",
            "Pop-ups without a click",
            privacy::popups_allowed(s, url),
            |s, view, on| s.set_popups_allowed(view, on),
        ),
    ))
    .child(entry(
        t,
        volume,
        "Sound",
        "",
        choice(t, "site-sound", "Sound", sound, |s, view, on| {
            s.set_site_sound(view, on)
        }),
    ))
}

/// A switch about the page in front, whichever that is when it's pressed.
fn choice(
    t: &ThemeTokens,
    key: &'static str,
    name: &'static str,
    is_on: bool,
    set: impl Fn(&mut State, ViewId, bool) + 'static,
) -> El {
    ui::switch(t, key, name, is_on, move |s, on, _| {
        if let Some(view) = s.active_view() {
            set(s, view, on);
        }
    })
}

fn describe(kind: PermissionKind) -> (&'static str, &'static Icon, &'static str) {
    match kind {
        PermissionKind::Camera => ("Camera", &icons::CAMERA, "site-camera"),
        PermissionKind::Microphone => ("Microphone", &icons::MIC, "site-microphone"),
        PermissionKind::Geolocation => ("Location", &icons::MAP_PIN, "site-location"),
        PermissionKind::Notifications => ("Notifications", &icons::BELL, "site-notifications"),
    }
}

fn permissions(s: &State, t: &ThemeTokens, view: ViewId, facts: &Facts) -> El {
    let own = |kind| {
        let info = facts.info.as_ref()?;
        let row = info.permissions.iter().find(|row| row.permission == kind)?;
        Some(row.setting)
    };
    let all = s.parts.site.all_permissions;
    let mut rows = col().w_full();
    let mut hidden = 0;
    for kind in KINDS {
        let usual = s.permission_default(kind);
        let now = own(kind).unwrap_or(usual);
        if !all && now == usual && !facts.asked.contains(&kind) {
            hidden += 1;
            continue;
        }
        let (name, icon, key) = describe(kind);
        let current = match now {
            PermissionSetting::Ask => "ask",
            PermissionSetting::Allow => "allow",
            PermissionSetting::Block => "block",
        };
        let options = [("ask", "Ask"), ("allow", "Allow"), ("block", "Block")];
        let control = ui::segmented(t, key, name, &options, current, move |s, value, _| {
            let setting = match value {
                "allow" => PermissionSetting::Allow,
                "block" => PermissionSetting::Block,
                _ => PermissionSetting::Ask,
            };
            s.set_site_permission(view, kind, setting);
        });
        rows = rows.child(entry(t, icon, name, "", control));
    }
    if hidden == 0 {
        return rows;
    }
    let name = if hidden == KINDS.len() {
        "Permissions"
    } else {
        "More permissions"
    };
    let more = row()
        .key("site-permissions")
        .role("button")
        .label(name)
        .w_full()
        .h(sp(t, 34.0))
        .px(sp(t, 10.0))
        .gap(sp(t, 12.0))
        .center_y()
        .on_press(on(|s: &mut State, tx: &mut Tx| {
            s.parts.site.all_permissions = true;
            tx.motion(s.motion().standard());
        }));
    let more = ui::pressable(
        t,
        ui::rounded(t, more, ui::item_radius(t)),
        Color::TRANSPARENT,
        true,
    )
    .child(ui::glyph(
        &icons::SLIDERS_HORIZONTAL,
        16.0,
        t.text_secondary,
    ))
    .child(
        ui::words(t, name, size::BODY, REGULAR, t.text)
            .grow(1.0)
            .a11y_hidden(),
    )
    .child(ui::glyph(&icons::CHEVRON_DOWN, 14.0, t.text_muted));
    rows.child(more)
}

fn zoom(s: &State, t: &ThemeTokens) -> El {
    let percent = (s.active_zoom() * 100.0).round();
    let step = |key: &'static str, name, icon, action: &'static str| {
        IconButton::new(key, name, icon)
            .small()
            .action(s, action)
            .build(t, move |s, tx| {
                run_action(s, action, None, tx);
            })
    };
    let control = row()
        .gap(2.0)
        .center_y()
        .child(step("site-zoom-out", "Zoom out", &icons::MINUS, "zoom.out"))
        .child(row().w(sp(t, 48.0)).center().child(ui::number(
            t,
            format!("{percent}%"),
            size::BODY,
            MEDIUM,
            t.text,
        )))
        .child(step("site-zoom-in", "Zoom in", &icons::PLUS, "zoom.in"));
    entry(t, &icons::ZOOM_IN, "Zoom", "", control)
}

fn data(t: &ThemeTokens, view: ViewId, facts: &Facts) -> El {
    let note = match (&facts.clearing, &facts.info) {
        (Clearing::Sure, _) => "This signs you out here.".to_string(),
        (Clearing::Busy, _) => "Clearing…".to_string(),
        (Clearing::Done, _) => "Cleared".to_string(),
        (Clearing::Failed, _) => "It could not be cleared.".to_string(),
        (Clearing::No, None) => "Not known yet".to_string(),
        (Clearing::No, Some(info)) => {
            let cookies = match info.cookies {
                0 => "No cookies".to_string(),
                1 => "1 cookie".to_string(),
                many => format!("{many} cookies"),
            };
            if info.stored_bytes == 0 {
                cookies
            } else {
                format!("{cookies}, {} stored", size_text(info.stored_bytes))
            }
        }
    };
    let empty = facts
        .info
        .as_ref()
        .is_none_or(|info| info.cookies == 0 && info.stored_bytes == 0);
    let (name, tone) = if facts.clearing == Clearing::Sure {
        ("Clear now", Tone::Danger)
    } else {
        ("Clear", Tone::Quiet)
    };
    let clear = ui::button_if(
        t,
        "site-clear",
        name,
        tone,
        facts.clearing != Clearing::Busy && !empty,
        move |s, tx| s.clear_site(view, tx),
    );
    entry(t, &icons::COOKIE, "Cookies and data", &note, clear)
}

fn reload(t: &ThemeTokens) -> El {
    row()
        .w_full()
        .pl(sp(t, 10.0))
        .pr(sp(t, 4.0))
        .pt(sp(t, 8.0))
        .pb(sp(t, 4.0))
        .gap(sp(t, 12.0))
        .center_y()
        .child(
            ui::words(
                t,
                "Changes apply after a reload.",
                size::SMALL,
                REGULAR,
                t.text_muted,
            )
            .grow(1.0),
        )
        .child(ui::button(
            t,
            "site-reload",
            "Reload",
            Tone::Primary,
            |s, tx| {
                s.close_popover(tx);
                run_action(s, "page.reload", None, tx);
            },
        ))
        .transition(rune::Transition::opacity())
}
