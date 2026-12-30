//! The page with all extensions.

use rune::{El, ScrollSpec, Transition, Tx, col, el, row};

use super::badge_colors;
use crate::icons;
use crate::shell::answer;
use crate::state::{ExtensionInfo, ExtensionPermissionGroup, Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, MEDIUM, REGULAR, STRONG, Tone, size, sp};

/// What extensions cannot do yet, in the words of somebody who tried one.
const LIMITS: &str = "Extensions are new in Solene, and some misbehave. If one comes from both \
stores, the addons.mozilla.org version usually works better. Ad blockers from the Chrome Web \
Store can't block yet. Extensions need the signature of a store, unless you allow others.";

pub(super) fn choose_file(_: &mut State, tx: &mut Tx) {
    let options = rune::FileDialogOptions {
        title: "Choose an extension".into(),
        ..Default::default()
    }
    .filter("Extensions", &["xpi", "crx"]);
    tx.open_file(
        options,
        answer(
            |s: &mut State, chosen: rune::FileDialogResult, _: &mut Tx| match chosen {
                Ok(Some(path)) => {
                    s.install_extension(&path);
                }
                Ok(None) => {}
                Err(_) => s.notify(Notice::new("The file window could not be opened")),
            },
        ),
    );
}

pub(super) fn permissions(t: &ThemeTokens, key: &str, groups: &[ExtensionPermissionGroup]) -> El {
    let mut all = col()
        .key(key.to_string())
        .role("list")
        .label("Permissions")
        .w_full()
        .gap(sp(t, 12.0));
    for group in groups {
        let lines = group.lines.iter().map(|line| {
            row()
                .role("listitem")
                .label(line.clone())
                .w_full()
                .gap(sp(t, 10.0))
                .child(
                    row()
                        .pt(2.0)
                        .child(ui::glyph(&icons::CHECK, 14.0, t.text_muted)),
                )
                .child(
                    ui::plain(t, line.clone(), size::BODY, REGULAR, t.text_secondary)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0)
                        .a11y_hidden(),
                )
        });
        let mut part = col().w_full().gap(sp(t, 6.0));
        if !group.heading.trim().is_empty() {
            part = part.child(ui::words(
                t,
                group.heading.clone(),
                size::SMALL,
                MEDIUM,
                t.text_muted,
            ));
        }
        all = all.child(part.children(lines));
    }
    all
}

fn name_of(extension: &ExtensionInfo) -> String {
    let name = extension.name.trim();
    if name.is_empty() {
        extension.id.clone()
    } else {
        name.to_string()
    }
}

fn picture(s: &State, t: &ThemeTokens, extension: &ExtensionInfo) -> El {
    let size = 28.0;
    match s.extensions.icon_pixels(&extension.id) {
        Some(icon) => el()
            .size(size, size)
            .radius(ui::radius(t, 6.0))
            .pixels(icon)
            .a11y_hidden(),
        None => ui::favicon(
            t,
            ui::Mark::Letter {
                title: &extension.name,
                host: &extension.id,
            },
            size,
        ),
    }
}

fn card(s: &State, t: &ThemeTokens, at: usize, extension: &ExtensionInfo) -> El {
    let name = name_of(extension);
    let id = extension.id.clone();
    let open = s.parts.extras.extensions.open.as_deref() == Some(id.as_str());
    let bad = extension.blocked || extension.load_error.is_some();
    let status = extension.status_label();
    let version = extension.version.trim();
    let mut facts = vec![status.to_string()];
    if !version.is_empty() {
        facts.insert(0, version.to_string());
    }
    if extension.is_update_pending {
        facts.push("Update waiting".into());
    }
    if extension.removed {
        facts.push("Removed".into());
    }
    let mut head = row()
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 12.0))
        .gap(sp(t, 14.0))
        .center_y()
        .child(picture(s, t, extension))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    ui::plain(t, name.clone(), size::BODY, STRONG, t.text)
                        .key(format!("extensions-name-{at}"))
                        .role("heading")
                        .truncate(),
                )
                .child(
                    ui::plain(
                        t,
                        facts.join("  ·  "),
                        size::SMALL,
                        REGULAR,
                        if bad { t.danger } else { t.text_muted },
                    )
                    .key(format!("extensions-status-{at}"))
                    .role("status")
                    .label(format!("Status: {status}")),
                ),
        );
    if let Some(action) = &extension.action
        && !action.badge_text.trim().is_empty()
    {
        let (fill, ink) = badge_colors(action, t);
        head = head.child(
            ui::badge(t, action.badge_text.clone(), fill, ink)
                .key(format!("extensions-badge-{at}"))
                .role("status")
                .label(format!("Badge: {}", action.badge_text)),
        );
    }
    let turned = id.clone();
    let more = id.clone();
    let title = if open { "Hide details" } else { "Show details" };
    let chevron = if open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    head = head
        .child(
            IconButton::new(
                format!("extensions-more-{at}"),
                format!("{title} of {name}"),
                chevron,
            )
            .small()
            .color(t.text_secondary)
            .build(t, move |s, tx| {
                let now = &mut s.parts.extras.extensions.open;
                *now = (now.as_deref() != Some(more.as_str())).then(|| more.clone());
                tx.motion(s.motion().standard());
            })
            .expanded(open),
        )
        .child(ui::switch(
            t,
            format!("extensions-enable-{at}"),
            format!("Use {name}"),
            extension.enabled,
            move |s, on, _| s.extension_set_enabled(&turned, on),
        ));
    let mut card = col()
        .key(format!("extensions-card-{at}"))
        .role("group")
        .label(format!("{name}, {status}"))
        .w_full()
        .child(head);
    if let Some(error) = extension
        .load_error
        .as_ref()
        .filter(|text| !text.is_empty())
    {
        card = card.child(
            row().w_full().px(sp(t, 16.0)).pb(sp(t, 12.0)).child(
                ui::plain(t, error.clone(), size::BODY, REGULAR, t.danger)
                    .key(format!("extensions-load-error-{at}"))
                    .role("alert")
                    .wrap(),
            ),
        );
    }
    if open {
        card = card.child(details(t, at, extension, &name));
    }
    card
}

fn details(t: &ThemeTokens, at: usize, extension: &ExtensionInfo, name: &str) -> El {
    let (pin, private, options, gone) = (
        extension.id.clone(),
        extension.id.clone(),
        extension.id.clone(),
        extension.id.clone(),
    );
    let line = |title: &str, note: &str, control: El| {
        col()
            .w_full()
            .child(row().w_full().px(sp(t, 16.0)).child(ui::rule(t)))
            .child(ui::setting_row(t, title, note, control))
    };
    let allowed = if extension.private_refused {
        ui::words(
            t,
            "Refused by the extension",
            size::SMALL,
            REGULAR,
            t.text_muted,
        )
    } else {
        ui::switch(
            t,
            format!("extensions-private-{at}"),
            format!("Allow {name} in private windows"),
            extension.private_allowed,
            move |s, on, _| s.extension_set_private_allowed(&private, on),
        )
    };
    let mut all = col()
        .key(format!("extensions-details-{at}"))
        .w_full()
        .transition(Transition::opacity())
        .transition_motion(t.motion.standard(), t.motion.quick())
        .child(line(
            "Show in toolbar",
            "",
            ui::switch(
                t,
                format!("extensions-pin-{at}"),
                format!("Show {name} in the toolbar"),
                extension.pinned,
                move |s, on, _| s.extension_set_pinned(&pin, on),
            ),
        ))
        .child(line("Private windows", "", allowed));
    if !extension.permissions.is_empty() {
        all = all.child(
            col()
                .w_full()
                .px(sp(t, 16.0))
                .gap(sp(t, 12.0))
                .child(ui::rule(t))
                .child(ui::words(t, "What it may do", size::BODY, MEDIUM, t.text))
                .child(permissions(
                    t,
                    &format!("extensions-permissions-{at}"),
                    &extension.permissions,
                )),
        );
    }
    let mut buttons = row()
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 14.0))
        .gap(sp(t, 8.0))
        .center_y()
        .child(
            ui::plain(t, extension.id.clone(), size::SMALL, REGULAR, t.text_muted)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    if extension.has_options {
        buttons = buttons.child(ui::button(
            t,
            format!("extensions-options-{at}"),
            "Options",
            Tone::Normal,
            move |s, _| s.extension_open_options(&options),
        ));
    }
    all.child(buttons.child(ui::button(
        t,
        format!("extensions-remove-{at}"),
        "Remove",
        Tone::Quiet,
        move |s, tx| {
            s.parts.extras.extensions.removing = Some(gone.clone());
            tx.focus("ext-remove-cancel", true);
            tx.motion(s.motion().standard());
        },
    )))
}

/// Its settings and data go too, and don't come back.
pub(super) fn removing(s: &State, t: &ThemeTokens) -> Option<El> {
    let id = s.parts.extras.extensions.removing.as_ref()?;
    let extension = s.extensions.installed.iter().find(|one| one.id == *id)?;
    let title = format!("Remove {}?", name_of(extension));
    let close = |s: &mut State, tx: &mut Tx| {
        s.parts.extras.extensions.removing = None;
        tx.motion(s.motion().standard());
    };
    let go = move |s: &mut State, tx: &mut Tx| {
        if let Some(id) = s.parts.extras.extensions.removing.clone() {
            s.extension_remove(&id);
        }
        close(s, tx);
    };
    Some(ui::question(
        t,
        "ext-remove",
        title.clone(),
        title,
        ui::dialog_text(t, "Its settings and data are deleted too."),
        [
            ui::button(t, "ext-remove-cancel", "Cancel", Tone::Normal, close),
            ui::button(t, "ext-remove-accept", "Remove", Tone::Danger, go),
        ],
        close,
    ))
}

pub(crate) fn page(s: &State, t: &ThemeTokens) -> El {
    let ui_state = &s.extensions;
    let head = row()
        .w_full()
        .gap(sp(t, 8.0))
        .center_y()
        .child(
            ui::words(t, "Extensions", size::TITLE, STRONG, t.text)
                .key("extensions-heading")
                .role("heading")
                .label("Extensions")
                .grow(1.0),
        )
        .child(
            IconButton::new("extensions-refresh", "Look again", &icons::ROTATE_CW)
                .color(t.text_secondary)
                .build(t, |s, _| {
                    s.refresh_extensions_now();
                }),
        )
        .child(ui::button(
            t,
            "extensions-install-submit",
            "Install from file",
            Tone::Normal,
            choose_file,
        ));
    let mut body = col()
        .w_full()
        .max_w(sp(t, 760.0))
        .px(sp(t, 24.0))
        .py(sp(t, 32.0))
        .gap(sp(t, 20.0))
        .child(head);
    if let Some(error) = &ui_state.install_error {
        body = body.child(
            ui::plain(t, error.clone(), size::BODY, REGULAR, t.danger)
                .key("extensions-install-error")
                .role("alert")
                .wrap(),
        );
    }
    if let Some(status) = &ui_state.install_status {
        body = body.child(
            ui::plain(t, status.clone(), size::BODY, REGULAR, t.text_secondary)
                .key("extensions-install-status")
                .role("status")
                .wrap(),
        );
    }
    body = if ui_state.installed.is_empty() {
        body.child(
            ui::empty_state(
                t,
                &icons::PUZZLE,
                "No extensions yet",
                "Add one from a store, or from a file.",
                None,
            )
            .key("extensions-empty"),
        )
    } else {
        let all = ui_state.installed.iter().enumerate();
        body.child(ui::group(t, all.map(|(at, one)| card(s, t, at, one))).key("extensions-list"))
    };
    body = body.children(super::defaults::missing(s, t));
    let store = |key: &str, name: &str, note: &str, address: &'static str| {
        let open = ui::button(t, key.to_string(), "Open", Tone::Normal, move |s, _| {
            s.open_url_in_new_tab(address)
        });
        ui::setting_row(t, name, note, open)
    };
    body = body.child(
        ui::group(
            t,
            [
                store(
                    "ext-store-mozilla",
                    "addons.mozilla.org",
                    "Open the page of an extension and press Add to Solene.",
                    "https://addons.mozilla.org/firefox/extensions/",
                ),
                store(
                    "ext-store-chrome",
                    "Chrome Web Store",
                    "Works the same way. Not every extension runs in Solene.",
                    "https://chromewebstore.google.com/category/extensions",
                ),
            ],
        )
        .key("extensions-stores"),
    );
    let unsigned = ui::switch(
        t,
        "ext-allow-unsigned",
        "Allow unsigned extensions",
        ui_state.allow_unsigned,
        |s, on, _| s.extension_set_allow_unsigned(on),
    );
    let mut developer = col().w_full().child(ui::setting_row(
        t,
        "Allow unsigned extensions",
        "For making and testing your own.",
        unsigned,
    ));
    if ui_state.allow_unsigned {
        developer = developer.child(
            row().w_full().px(sp(t, 16.0)).pb(sp(t, 14.0)).child(
                ui::words(
                    t,
                    "An unsigned extension can be changed by anybody on its way to you.",
                    size::SMALL,
                    REGULAR,
                    t.danger,
                )
                .key("extensions-unsigned-warning")
                .role("alert")
                .wrap(),
            ),
        );
    }
    body = body.child(ui::group(t, [developer])).child(
        ui::words(t, LIMITS, size::SMALL, REGULAR, t.text_muted)
            .key("extensions-limits")
            .role("note")
            .wrap(),
    );
    col()
        .key("extensions-page")
        .role("main")
        .label("Extensions")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}
