//! Extensions manager page (`solene://extensions`), install/permission modals
//! and the dismissible extension notice.

use rune::{Color, Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text, text_input};
use solene_core::{Density, TabState};

use crate::icons::{INFO, PUZZLE, SHIELD, TRIANGLE_ALERT};
use crate::shell::Shell;
use crate::state::{
    EXTENSION_INSTALL_PATH_KEY, ExtensionActionInfo, ExtensionInfo, ExtensionPermissionGroup, State,
};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, input_font, radius_for, ui_font, ui_label, ui_text};

fn page_padding(density: Density, spacing: f32) -> f32 {
    (match density {
        Density::Compact => 18.0,
        Density::Normal => 28.0,
        Density::Roomy => 38.0,
    }) * spacing
}

pub(crate) fn badge_colors(action: &ExtensionActionInfo, t: &ThemeTokens) -> (Color, Color) {
    let background = action
        .badge_background
        .map(|[r, g, b, a]| Color::srgba_u8(r, g, b, a))
        .unwrap_or(t.accent);
    let foreground = action
        .badge_text_color
        .map(|[r, g, b, a]| Color::srgba_u8(r, g, b, a))
        .unwrap_or(t.accent_text);
    (background, foreground)
}

pub(crate) fn badge_chip(action: &ExtensionActionInfo, t: &ThemeTokens, key: String) -> El {
    let (background, foreground) = badge_colors(action, t);
    let badge = if action.badge_text.trim().is_empty() {
        "--".to_string()
    } else {
        action.badge_text.clone()
    };
    row()
        .key(key)
        .role("status")
        .label(format!("Badge: {badge}"))
        .min_w(20.0)
        .h(18.0)
        .px(5.0)
        .center()
        .radius(radius_for(t, 9.0))
        .fill(background)
        .child(
            text(badge)
                .font(ui_font(t, 10.0, 700.0))
                .color(foreground)
                .a11y_hidden(),
        )
}

#[allow(clippy::too_many_arguments)]
fn ext_button(
    key: impl Into<String>,
    label: impl Into<String>,
    visual: impl Into<String>,
    primary: bool,
    enabled: bool,
    focused: bool,
    autofocus: bool,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    let visual = visual.into();
    let fill = if !enabled {
        t.control_hover
    } else if primary {
        t.accent
    } else {
        t.control_hover
    };
    let hover = if !enabled {
        t.control_hover
    } else if primary {
        t.accent.alpha(0.9)
    } else {
        t.control_pressed
    };
    let press = if !enabled {
        t.control_hover
    } else if primary {
        t.accent.alpha(0.8)
    } else {
        t.divider
    };
    let text_color = if !enabled {
        t.text_muted
    } else if primary {
        t.accent_text
    } else {
        t.text
    };
    let mut button = row()
        .key(key.clone())
        .role("button")
        .label(label)
        .h(32.0)
        .px(12.0)
        .center_y()
        .radius(t.radius_button)
        .fill(fill)
        .hover(hover)
        .press(press)
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return();
    if enabled {
        button = button.on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_press(s, tx)
        }));
    }
    if autofocus && enabled {
        button = button.autofocus();
    }
    button = button.child(
        ui_text(visual, t, 12.0, 600.0, text_color)
            .truncate()
            .a11y_hidden(),
    );
    focus_border(button, t, focused && enabled, None)
}

fn section_card(key: &'static str, title: &'static str, detail: &str, t: &ThemeTokens) -> El {
    col()
        .key(key)
        .role("region")
        .label(title)
        .w_full()
        .gap(10.0)
        .padding(16.0)
        .radius(t.radius_card)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .child(
            ui_text(title, t, 16.0, 650.0, t.text)
                .key(format!("{key}-heading"))
                .role("heading")
                .label(title),
        )
        .child(
            text(ui_label(detail, t))
                .font(ui_font(t, 11.5, 400.0))
                .color(t.text_muted)
                .wrap()
                .a11y_hidden(),
        )
}

fn status_line(message: impl Into<String>, error: bool, key: &'static str, t: &ThemeTokens) -> El {
    let message = message.into();
    let color = if error { t.danger } else { t.text_secondary };
    let fill = if error {
        t.accent_soft
    } else {
        t.control_hover
    };
    row()
        .key(key)
        .role(if error { "alert" } else { "status" })
        .label(message.clone())
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .center_y()
        .radius(t.radius_button)
        .fill(fill)
        .child(
            text(message)
                .font(ui_font(t, 12.5, 500.0))
                .color(color)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .a11y_hidden(),
        )
}

fn reasons_list(lines: &[String], t: &ThemeTokens, t_key: &str) -> El {
    let mut list = col().key(t_key.to_string()).role("list").w_full().gap(3.0);
    for line in lines {
        list = list.child(
            text(format!("• {}", ui_label(line.clone(), t)))
                .font(ui_font(t, 12.0, 400.0))
                .color(t.text_secondary)
                .wrap()
                .a11y_hidden(),
        );
    }
    list
}

fn permission_groups(groups: &[ExtensionPermissionGroup], t: &ThemeTokens, key: &str) -> El {
    let summary = groups
        .iter()
        .flat_map(|group| group.lines.iter())
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let label = if summary.is_empty() {
        "Permissions".to_string()
    } else {
        format!("Permissions: {summary}")
    };
    let mut col_el = col()
        .key(key.to_string())
        .role("group")
        .label(label)
        .w_full()
        .gap(6.0);
    for (group_index, group) in groups.iter().enumerate() {
        if !group.heading.trim().is_empty() {
            col_el = col_el.child(
                ui_text(group.heading.clone(), t, 12.5, 600.0, t.text)
                    .wrap()
                    .a11y_hidden(),
            );
        }
        if !group.lines.is_empty() {
            col_el = col_el.child(reasons_list(
                &group.lines,
                t,
                &format!("{key}-lines-{group_index}"),
            ));
        }
    }
    col_el
}

fn switch_option(
    key: &'static str,
    label: &'static str,
    description: &str,
    checked: bool,
    t: &ThemeTokens,
    on_toggle: impl Fn(&mut State, bool, &mut Tx) + 'static,
) -> El {
    let mut track = row()
        .size(34.0, 20.0)
        .radius(radius_for(t, 10.0))
        .px(2.0)
        .items_center()
        .fill(if checked { t.accent } else { t.control_pressed })
        .a11y_hidden();
    track = if checked {
        track.justify_end()
    } else {
        track.justify_start()
    };
    let knob = el()
        .size(14.0, 14.0)
        .radius(radius_for(t, 7.0))
        .fill(if checked {
            t.accent_text
        } else {
            t.text_secondary
        })
        .a11y_hidden();
    row()
        .key(key)
        .role("switch")
        .label(label)
        .description(description)
        .checked(checked)
        .w_full()
        .min_h(34.0)
        .px(8.0)
        .py(5.0)
        .gap(10.0)
        .center_y()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(t.control_hover)
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_toggle(s, !checked, tx)
        }))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(ui_text(label, t, 12.5, 550.0, t.text).wrap().a11y_hidden())
                .child(
                    text(ui_label(description, t))
                        .font(ui_font(t, 11.0, 400.0))
                        .color(t.text_muted)
                        .wrap()
                        .a11y_hidden(),
                ),
        )
        .child(track.child(knob))
}

fn extension_card(s: &State, t: &ThemeTokens, index: usize, extension: &ExtensionInfo) -> El {
    let name = if extension.name.trim().is_empty() {
        extension.id.clone()
    } else {
        extension.name.clone()
    };
    let status = extension.status_label();
    let status_color = if extension.blocked || extension.load_error.is_some() {
        t.danger
    } else if extension.loaded && extension.enabled {
        t.text_secondary
    } else {
        t.text_muted
    };
    let mut card = col()
        .key(format!("extensions-card-{index}"))
        .role("listitem")
        .label(format!("{name}, {status}"))
        .w_full()
        .gap(8.0)
        .padding(14.0)
        .radius(t.radius_card)
        .fill(t.page_bg)
        .border(1.0, t.divider);

    let meta = if extension.version.trim().is_empty() {
        extension.id.clone()
    } else {
        format!("v{} · {}", extension.version.trim(), extension.id)
    };
    let leading_icon = if let Some(px) = s.extensions.icon_pixels(&extension.id) {
        el().size(24.0, 24.0)
            .radius(radius_for(t, 4.0))
            .pixels(px)
            .a11y_hidden()
    } else {
        row()
            .size(24.0, 24.0)
            .center()
            .radius(radius_for(t, 4.0))
            .fill(t.control_hover)
            .child(icon(&PUZZLE, 14.0).color(t.text_secondary).a11y_hidden())
            .a11y_hidden()
    };
    let mut header = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(leading_icon)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    ui_text(name.clone(), t, 14.0, 650.0, t.text)
                        .key(format!("extensions-name-{index}"))
                        .role("heading")
                        .label(name.clone())
                        .truncate(),
                )
                .child(
                    text(ui_label(meta, t))
                        .font(ui_font(t, 11.0, 400.0))
                        .color(t.text_muted)
                        .truncate()
                        .a11y_hidden(),
                ),
        );
    if let Some(action) = &extension.action {
        let action_title = action.accessible_title(&name);
        header = header.child(
            col()
                .gap(3.0)
                .items_center()
                .child(
                    ui_text(action_title.clone(), t, 11.5, 500.0, t.text_secondary)
                        .key(format!("extensions-action-title-{index}"))
                        .label(format!("Toolbar action: {action_title}"))
                        .truncate(),
                )
                .child(badge_chip(action, t, format!("extensions-badge-{index}"))),
        );
    }
    card = card.child(header);

    let mut status_row = row().w_full().gap(8.0).center_y().child(
        ui_text(status, t, 11.5, 600.0, status_color)
            .key(format!("extensions-status-{index}"))
            .role("status")
            .label(format!("Status: {status}")),
    );
    if extension.is_update_pending {
        status_row = status_row.child(ui_text("Update pending", t, 11.0, 500.0, t.text_muted));
    }
    if extension.removed {
        status_row = status_row.child(ui_text("Removed", t, 11.0, 500.0, t.text_muted));
    }
    if !extension.loaded && !extension.blocked && extension.enabled {
        status_row = status_row.child(ui_text("Not active", t, 11.0, 500.0, t.text_muted));
    }
    card = card.child(status_row);

    if let Some(error) = &extension.load_error {
        card = card.child(
            ui_text(error.clone(), t, 12.0, 500.0, t.danger)
                .key(format!("extensions-load-error-{index}"))
                .role("alert")
                .label(error.clone())
                .wrap(),
        );
    }
    if extension.blocked {
        card = card.child(
            ui_text(
                "This extension was blocked by the engine and is not loaded.",
                t,
                11.5,
                400.0,
                t.text_secondary,
            )
            .wrap()
            .a11y_hidden(),
        );
    }

    if !extension.permissions.is_empty() {
        card = card.child(
            col()
                .w_full()
                .gap(4.0)
                .child(ui_text("Permissions", t, 11.5, 600.0, t.text_secondary).a11y_hidden())
                .child(permission_groups(
                    &extension.permissions,
                    t,
                    &format!("extensions-permissions-{index}"),
                )),
        );
    }

    let pinned = extension.pinned;
    let enabled = extension.enabled;
    let has_options = extension.has_options;
    let private_allowed = extension.private_allowed;
    let private_refused = extension.private_refused;
    let pin_key = format!("extensions-pin-{index}");
    let pin_focused = s.focused_key.as_deref() == Some(pin_key.as_str());
    let pin_label = if pinned {
        format!("Unpin {name} from toolbar")
    } else {
        format!("Pin {name} to toolbar")
    };
    let pin_action_label = if pinned { "Unpin" } else { "Pin" };
    let enable_key = format!("extensions-enable-{index}");
    let enable_focused = s.focused_key.as_deref() == Some(enable_key.as_str());
    let enable_label = if enabled {
        format!("Disable {name}")
    } else {
        format!("Enable {name}")
    };
    let enable_action_label = if enabled { "Disable" } else { "Enable" };
    let remove_key = format!("extensions-remove-{index}");
    let remove_focused = s.focused_key.as_deref() == Some(remove_key.as_str());

    let id = extension.id.clone();
    let mut actions = row()
        .key(format!("extensions-actions-{index}"))
        .w_full()
        .gap(6.0)
        .items_center()
        .child(ext_button(
            pin_key,
            pin_label,
            pin_action_label,
            false,
            true,
            pin_focused,
            false,
            t,
            move |s, _tx| s.extension_set_pinned(&id, !pinned),
        ));
    let id = extension.id.clone();
    actions = actions.child(ext_button(
        enable_key,
        enable_label,
        enable_action_label,
        false,
        true,
        enable_focused,
        false,
        t,
        move |s, _tx| s.extension_set_enabled(&id, !enabled),
    ));
    if has_options {
        let options_key = format!("extensions-options-{index}");
        let options_focused = s.focused_key.as_deref() == Some(options_key.as_str());
        let id = extension.id.clone();
        actions = actions.child(ext_button(
            options_key,
            format!("Options for {name}"),
            "Options",
            false,
            true,
            options_focused,
            false,
            t,
            move |s, _tx| s.extension_open_options(&id),
        ));
    }
    let id = extension.id.clone();
    actions = actions.child(ext_button(
        remove_key,
        format!("Remove {name}"),
        "Remove",
        false,
        true,
        remove_focused,
        false,
        t,
        move |s, _tx| s.extension_remove(&id),
    ));
    card = card.child(actions);

    let private_key = format!("extensions-private-{index}");
    let private_focused = s.focused_key.as_deref() == Some(private_key.as_str());
    let private_enabled = !private_refused;
    let private_description = if private_refused {
        "This extension does not allow private windows."
    } else {
        "Allow this extension in private windows."
    };
    let mut private_toggle = row()
        .key(private_key)
        .role("checkbox")
        .label(format!("Allow {name} in private windows"))
        .description(private_description)
        .checked(private_allowed)
        .disabled(!private_enabled)
        .w_full()
        .min_h(30.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(if private_enabled {
            t.control_hover
        } else {
            Color::TRANSPARENT
        })
        .press(if private_enabled {
            t.control_pressed
        } else {
            Color::TRANSPARENT
        })
        .focusable(private_enabled)
        .press_on_return();
    if private_enabled {
        let id = extension.id.clone();
        let next = !private_allowed;
        private_toggle =
            private_toggle.on_press(crate::shell::on(move |s: &mut State, _tx: &mut Tx| {
                s.extension_set_private_allowed(&id, next)
            }));
    }
    let marker = el()
        .size(16.0, 16.0)
        .center()
        .radius(radius_for(t, 4.0))
        .fill(if private_allowed {
            t.accent
        } else {
            t.control_hover
        })
        .border(
            1.0,
            if private_allowed {
                t.accent
            } else {
                t.page_card_border
            },
        )
        .a11y_hidden();
    private_toggle = private_toggle.child(marker).child(
        ui_text(
            "Allow in private windows",
            t,
            12.0,
            500.0,
            if private_enabled {
                t.text
            } else {
                t.text_muted
            },
        )
        .grow(1.0)
        .min_w(0.0)
        .wrap()
        .a11y_hidden(),
    );
    if !private_enabled {
        private_toggle = private_toggle.child(
            ui_text(
                "Private windows refused by this extension",
                t,
                11.0,
                400.0,
                t.text_muted,
            )
            .a11y_hidden(),
        );
    }
    card = card.child(focus_border(private_toggle, t, private_focused, None));
    card
}

pub(crate) fn manager_page(s: &State, t: &ThemeTokens, _tab: &TabState) -> El {
    let pad = page_padding(s.config.appearance.density, t.spacing);
    let refresh_focused = s.focused_key.as_deref() == Some("extensions-refresh");
    let mut page = col()
        .key("extensions-page")
        .role("region")
        .label("Extensions")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(pad)
        .gap(16.0)
        .scroll(ScrollSpec::default());

    page = page.child(
        row()
            .key("extensions-header")
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                ui_text("Extensions", t, 24.0, 650.0, t.text)
                    .key("extensions-heading")
                    .role("heading")
                    .label("Extensions")
                    .grow(1.0),
            )
            .child(ext_button(
                "extensions-refresh",
                "Refresh extensions",
                "Refresh",
                false,
                true,
                refresh_focused,
                false,
                t,
                |s, _tx| {
                    s.refresh_extensions_now();
                },
            )),
    );

    // Honest limits text.
    let mut limits = col()
        .key("extensions-limits")
        .role("note")
        .label("Extension limitations")
        .w_full()
        .gap(4.0)
        .padding(14.0)
        .radius(t.radius_card)
        .fill(t.sidebar_bg)
        .border(1.0, t.divider)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(icon(&INFO, 14.0).color(t.text_muted).a11y_hidden())
                .child(ui_text("Extension support limits", t, 12.5, 600.0, t.text).a11y_hidden()),
        );
    for line in [
        "Manifest V3 extensions that only have a background service worker are refused by the engine. Many Chrome extensions are built this way; Firefox builds often are not.",
        "Extension support is preliminary: some extensions may install and still misbehave.",
        "Unsigned extensions are blocked by default. Use the developer setting below to allow them while testing.",
        "Solene does not promise Chrome Web Store compatibility.",
    ] {
        limits = limits.child(
            text(format!("• {}", ui_label(line, t)))
                .font(ui_font(t, 11.5, 400.0))
                .color(t.text_secondary)
                .wrap()
                .a11y_hidden(),
        );
    }
    page = page.child(limits);

    // Install from file.
    let install_focused =
        s.focused_key.as_deref() == Some(EXTENSION_INSTALL_PATH_KEY) || s.extensions.install_focus;
    let mut install_section = section_card(
        "extensions-install-section",
        "Install from file",
        "Enter the absolute path to an extension .xpi file. Solene asks for confirmation before installing.",
        t,
    );
    let install_input = text_input(
        &s.extensions.install_path,
        input_font(t, 13.0, 400.0).lh(24.0),
    )
    .key(EXTENSION_INSTALL_PATH_KEY)
    .role("textbox")
    .label("Extension file path (.xpi)")
    .description("Absolute path to a signed .xpi extension file")
    .single_line()
    .select_all_on_focus(true)
    .w_full()
    .h(36.0)
    .px(10.0)
    .radius(t.radius_button)
    .fill(t.address_bg)
    .color(t.address_text)
    .placeholder(
        ui_label("/home/user/Downloads/addon.xpi", t),
        t.address_placeholder,
    )
    .on_edit(crate::shell::edit(|s: &mut State| {
        &mut s.extensions.install_path
    }))
    .on_input_change(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
        s.extensions.install_error = None;
    }))
    .on_input_key(crate::shell::on_key(
        |s: &mut State, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
            Key::Escape => {
                if s.extensions.install_path.text.is_empty() {
                    false
                } else {
                    s.extensions.install_path.text.clear();
                    s.extensions.install_error = None;
                    true
                }
            }
            _ => false,
        },
    ))
    .on_submit(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
        let _ = s.submit_extension_install();
    }));
    let install_row = row()
        .key("extensions-install-row")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(focus_border(
            install_input,
            t,
            install_focused,
            Some(t.address_border),
        ));
    let install_button_focused = s.focused_key.as_deref() == Some("extensions-install-submit");
    install_section = install_section
        .child(install_row)
        .child(row().w_full().justify_end().child(ext_button(
            "extensions-install-submit",
            "Install extension",
            "Install",
            true,
            true,
            install_button_focused,
            false,
            t,
            |s, _tx| {
                let _ = s.submit_extension_install();
            },
        )));
    if let Some(error) = &s.extensions.install_error {
        install_section = install_section.child(status_line(
            error.clone(),
            true,
            "extensions-install-error",
            t,
        ));
    }
    if s.extensions.install_pending || s.extensions.install_status.is_some() {
        let status = s
            .extensions
            .install_status
            .clone()
            .unwrap_or_else(|| "Installing extension…".to_string());
        install_section =
            install_section.child(status_line(status, false, "extensions-install-status", t));
    }
    page = page.child(install_section);

    // Developer setting.
    let mut developer = section_card(
        "extensions-developer-section",
        "Developer settings",
        "These options are for testing and development.",
        t,
    );
    developer = developer.child(switch_option(
        "ext-allow-unsigned",
        "Allow unsigned extensions",
        "Developer setting: unsigned extensions are blocked by default. Only enable this for extensions you trust.",
        s.extensions.allow_unsigned,
        t,
        |s, enabled, _tx| s.extension_set_allow_unsigned(enabled),
    ));
    if s.extensions.allow_unsigned {
        developer = developer.child(
            ui_text(
                "Warning: unsigned extensions bypass the engine's signature check.",
                t,
                11.5,
                500.0,
                t.danger,
            )
            .key("extensions-unsigned-warning")
            .role("alert")
            .wrap(),
        );
    }
    page = page.child(developer);

    // Installed extensions.
    let mut installed = section_card(
        "extensions-installed-section",
        "Installed extensions",
        if s.extensions.installed.is_empty() {
            "No extensions installed."
        } else {
            "Manage installed extensions, permissions, toolbar buttons and private windows."
        },
        t,
    );
    if s.extensions.installed.is_empty() {
        installed = installed.child(
            col()
                .key("extensions-empty")
                .role("status")
                .label("No extensions installed")
                .w_full()
                .py(24.0)
                .items_center()
                .gap(4.0)
                .child(
                    ui_text("No extensions installed", t, 14.0, 600.0, t.text_secondary)
                        .a11y_hidden(),
                )
                .child(
                    ui_text(
                        "Install a signed .xpi extension above to get started.",
                        t,
                        12.0,
                        400.0,
                        t.text_muted,
                    )
                    .a11y_hidden(),
                ),
        );
    } else {
        let mut list = col()
            .key("extensions-list")
            .role("list")
            .label("Installed extensions")
            .w_full()
            .gap(8.0);
        for (index, extension) in s.extensions.installed.iter().enumerate() {
            list = list.child(extension_card(s, t, index, extension));
        }
        installed = installed.child(list);
    }
    page = page.child(installed);
    page
}

// ---------------------------------------------------------------------------
// Install and permission modals
// ---------------------------------------------------------------------------

fn modal_scrim(key: &'static str, card: El, t: &ThemeTokens) -> El {
    el().key(key)
        .role("presentation")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .hit()
        .fill(Color::BLACK.alpha(if t.dark { 0.5 } else { 0.35 }))
        .child(card)
}

fn install_modal(s: &State, t: &ThemeTokens) -> El {
    let Some(prompt) = &s.extensions.install_prompt else {
        return el().key("ext-install-empty");
    };
    let title = if prompt.title.trim().is_empty() {
        "Install extension"
    } else {
        prompt.title.trim()
    };
    let cancel_focused = s.focused_key.as_deref() == Some("ext-install-cancel");
    let accept_focused = s.focused_key.as_deref() == Some("ext-install-accept");

    let card = col()
        .key("ext-install-card")
        .role("alertdialog")
        .label(format!("Install extension: {title}"))
        .modal_tx(
            false,
            crate::shell::on(|s: &mut State, _tx: &mut Tx| {
                s.answer_extension_install(false);
            }),
        )
        .w(500.0)
        .max_h(660.0)
        .padding(20.0)
        .gap(12.0)
        .radius(t.radius_card)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .shadow(
            12.0,
            32.0,
            Color::BLACK.alpha(if t.dark { 0.5 } else { 0.18 }),
        );

    let mut card = card.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(icon(&PUZZLE, 16.0).color(t.accent).a11y_hidden())
            .child(
                ui_text(title.to_string(), t, 16.0, 650.0, t.text)
                    .key("ext-install-title")
                    .role("heading")
                    .label(title.to_string())
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            ),
    );
    if !prompt.version_line.trim().is_empty() {
        card = card.child(
            ui_text(
                prompt.version_line.clone(),
                t,
                12.0,
                500.0,
                t.text_secondary,
            )
            .key("ext-install-version")
            .wrap(),
        );
    }
    if !prompt.intro.trim().is_empty() {
        card = card.child(
            ui_text(prompt.intro.clone(), t, 13.0, 400.0, t.text_secondary)
                .key("ext-install-intro")
                .wrap()
                .max_w(460.0),
        );
    }

    let mut body = col()
        .key("ext-install-body")
        .w_full()
        .max_h(430.0)
        .gap(10.0)
        .scroll(ScrollSpec::default());

    if !prompt.is_signed {
        body = body.child(
            row()
                .key("ext-install-unsigned-warning")
                .role("alert")
                .label("Unsigned extension warning")
                .w_full()
                .gap(8.0)
                .padding(10.0)
                .radius(t.radius_button)
                .fill(t.accent_soft)
                .child(icon(&TRIANGLE_ALERT, 15.0).color(t.danger).a11y_hidden())
                .child(
                    text(ui_label(
                        "This extension is unsigned. Unsigned extensions can be dangerous; only install it if you trust where it came from.",
                        t,
                    ))
                    .font(ui_font(t, 12.0, 500.0))
                    .color(t.danger)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap()
                    .a11y_hidden(),
                ),
        );
    }
    if !prompt.notice.trim().is_empty() {
        body = body.child(
            ui_text(prompt.notice.clone(), t, 12.5, 500.0, t.danger)
                .key("ext-install-notice")
                .role("alert")
                .label(prompt.notice.clone())
                .wrap(),
        );
    }
    if prompt.is_reapproval {
        body = body.child(
            ui_text(
                "This extension is asking for new permissions to be approved.",
                t,
                12.0,
                500.0,
                t.text_secondary,
            )
            .wrap()
            .a11y_hidden(),
        );
    }
    if prompt.replaces_folder_copy {
        body = body.child(
            ui_text(
                "Installing will replace the unpacked copy of this extension.",
                t,
                12.0,
                400.0,
                t.text_secondary,
            )
            .wrap()
            .a11y_hidden(),
        );
    }
    if !prompt.groups.is_empty() {
        body = body.child(permission_groups(
            &prompt.groups,
            t,
            "ext-install-permissions",
        ));
    }
    if let Some(kept_intro) = &prompt.kept_intro {
        body = body.child(
            ui_text(kept_intro.clone(), t, 12.5, 600.0, t.text_secondary)
                .wrap()
                .a11y_hidden(),
        );
    }
    if !prompt.kept_groups.is_empty() {
        body = body.child(
            col()
                .w_full()
                .gap(4.0)
                .child(ui_text("Kept permissions", t, 12.0, 600.0, t.text_secondary).a11y_hidden())
                .child(permission_groups(
                    &prompt.kept_groups,
                    t,
                    "ext-install-kept-permissions",
                )),
        );
    }
    card = card.child(body);

    card.child(
        row()
            .w_full()
            .gap(8.0)
            .justify_end()
            .items_center()
            .child(ext_button(
                "ext-install-cancel",
                "Cancel",
                "Cancel",
                true,
                true,
                cancel_focused,
                true,
                t,
                |s, _tx| {
                    s.answer_extension_install(false);
                },
            ))
            .child(ext_button(
                "ext-install-accept",
                "Add",
                "Add",
                false,
                true,
                accept_focused,
                false,
                t,
                |s, _tx| {
                    s.answer_extension_install(true);
                },
            )),
    )
}

fn permission_modal(s: &State, t: &ThemeTokens) -> El {
    let Some(prompt) = &s.extensions.permission_prompt else {
        return el().key("ext-perm-empty");
    };
    let title = if prompt.title.trim().is_empty() {
        "Extension permissions"
    } else {
        prompt.title.trim()
    };
    let deny_focused = s.focused_key.as_deref() == Some("ext-perm-deny");
    let allow_focused = s.focused_key.as_deref() == Some("ext-perm-allow");
    let card = col()
        .key("ext-perm-card")
        .role("alertdialog")
        .label(title.to_string())
        .modal_tx(
            false,
            crate::shell::on(|s: &mut State, _tx: &mut Tx| {
                s.answer_extension_permission(false);
            }),
        )
        .w(480.0)
        .max_h(620.0)
        .padding(20.0)
        .gap(12.0)
        .radius(t.radius_card)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .shadow(
            12.0,
            32.0,
            Color::BLACK.alpha(if t.dark { 0.5 } else { 0.18 }),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(icon(&SHIELD, 16.0).color(t.accent).a11y_hidden())
                .child(
                    ui_text(title.to_string(), t, 16.0, 650.0, t.text)
                        .key("ext-perm-title")
                        .role("heading")
                        .label(title.to_string())
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                ),
        );
    let mut body = col()
        .key("ext-perm-body")
        .w_full()
        .max_h(380.0)
        .gap(10.0)
        .scroll(ScrollSpec::default());
    if !prompt.intro.trim().is_empty() {
        body = body.child(
            ui_text(prompt.intro.clone(), t, 13.0, 400.0, t.text_secondary)
                .key("ext-perm-intro")
                .wrap()
                .max_w(440.0),
        );
    }
    if !prompt.groups.is_empty() {
        body = body.child(permission_groups(&prompt.groups, t, "ext-perm-permissions"));
    }
    card.child(body).child(
        row()
            .w_full()
            .gap(8.0)
            .justify_end()
            .items_center()
            .child(ext_button(
                "ext-perm-deny",
                "Deny",
                "Deny",
                true,
                true,
                deny_focused,
                true,
                t,
                |s, _tx| {
                    s.answer_extension_permission(false);
                },
            ))
            .child(ext_button(
                "ext-perm-allow",
                "Allow",
                "Allow",
                false,
                true,
                allow_focused,
                false,
                t,
                |s, _tx| {
                    s.answer_extension_permission(true);
                },
            )),
    )
}

/// Topmost extension modal (permission prompt when both exist).
pub(crate) fn modals(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    if s.extensions.permission_prompt.is_some() {
        return Some(modal_scrim("ext-perm-scrim", permission_modal(s, t), t));
    }
    if s.extensions.install_prompt.is_some() {
        return Some(modal_scrim("ext-install-scrim", install_modal(s, t), t));
    }
    None
}

pub(crate) fn notice(s: &State, t: &ThemeTokens, win_w: f32) -> Option<El> {
    let notice = s.extensions.notice.as_ref()?;
    let title = if notice.title.trim().is_empty() {
        "Extensions".to_string()
    } else {
        notice.title.clone()
    };
    let accessible = if notice.text.trim().is_empty() {
        title.clone()
    } else {
        format!("{title}: {}", notice.text)
    };
    let x = (win_w - 372.0).max(8.0);
    let y = 48.0;
    let dismiss_focused = s.focused_key.as_deref() == Some("ext-notice-dismiss");
    Some(
        col()
            .key("ext-notice")
            .role("status")
            .label(accessible)
            .absolute(x, y)
            .w(360.0)
            .padding(12.0)
            .gap(8.0)
            .radius(t.radius_card)
            .fill(t.page_card_bg)
            .border(1.0, t.page_card_border)
            .shadow(
                8.0,
                24.0,
                Color::BLACK.alpha(if t.dark { 0.45 } else { 0.16 }),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(icon(&PUZZLE, 14.0).color(t.accent).a11y_hidden())
                    .child(
                        ui_text(title, t, 12.5, 650.0, t.text)
                            .key("ext-notice-title")
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate()
                            .a11y_hidden(),
                    )
                    .child(ext_button(
                        "ext-notice-dismiss",
                        "Dismiss extension notice",
                        "Dismiss",
                        false,
                        true,
                        dismiss_focused,
                        false,
                        t,
                        |s, _tx| s.dismiss_extension_notice(),
                    )),
            )
            .child(
                ui_text(notice.text.clone(), t, 12.0, 400.0, t.text_secondary)
                    .key("ext-notice-text")
                    .wrap()
                    .a11y_hidden(),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;
    use crate::state::{on_app_key, poll_state};
    use rune::{Env, Mods, Runtime};
    use solene_core::{AppearanceMode, LoadState};
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct FakeEngine {
        commands: CommandLog,
        events: EventQueue,
    }

    impl FakeEngine {
        fn new() -> (Self, CommandLog, EventQueue) {
            let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
            let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
            (
                Self {
                    commands: Arc::clone(&commands),
                    events: Arc::clone(&events),
                },
                commands,
                events,
            )
        }
    }

    impl Engine for FakeEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            self.events.lock().unwrap().pop_front()
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    fn fake_state() -> (State, CommandLog, EventQueue) {
        let (engine, commands, events) = FakeEngine::new();
        (State::for_test(Box::new(engine)), commands, events)
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn runtime(state: State) -> Runtime<Shell> {
        let mut rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.on_key = Some(crate::shell::key);
        rt
    }

    fn sample_state_json() -> String {
        r#"{
            "allow_unsigned": false,
            "active_view": 5,
            "extensions": [
                {
                    "id": "sample@example",
                    "name": "Sample Extension",
                    "version": "1.2.3",
                    "enabled": true,
                    "loaded": true,
                    "blocked": false,
                    "load_error": null,
                    "pinned": true,
                    "has_options": true,
                    "has_sidebar": true,
                    "opens_sidebar": false,
                    "private_allowed": false,
                    "private_refused": false,
                    "is_update_pending": false,
                    "permissions": [{"heading": "Permissions", "lines": ["Read pages", "Block requests"]}],
                    "action": {
                        "title": "Sample",
                        "badge_text": "7",
                        "badge_background_color": [10, 20, 30, 255],
                        "badge_text_color": [240, 240, 240, 255],
                        "enabled": true,
                        "opens_sidebar": false,
                        "has_popup": true,
                        "has_icon": true
                    }
                },
                {
                    "id": "blocked@example",
                    "name": "Blocked One",
                    "version": "0.1",
                    "enabled": false,
                    "loaded": false,
                    "blocked": true,
                    "load_error": "Manifest V3 background service workers are not supported.",
                    "pinned": false,
                    "has_options": false,
                    "private_allowed": false,
                    "private_refused": true,
                    "is_update_pending": false,
                    "permissions": []
                }
            ],
            "toolbar": [
                {
                    "extension_id": "sample@example",
                    "name": "Sample Extension",
                    "title": "Sample",
                    "badge_text": "7",
                    "badge_background_color": [10, 20, 30, 255],
                    "badge_text_color": [240, 240, 240, 255],
                    "enabled": true,
                    "opens_sidebar": false,
                    "has_popup": true,
                    "has_icon": true,
                    "pinned": true
                }
            ],
            "shortcuts": [],
            "sidebars": [],
            "sidebar": null,
            "popup": null
        }"#
        .to_string()
    }

    fn manager_state(with_view: bool) -> (State, CommandLog) {
        let (mut state, commands, _events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "solene://extensions".to_string();
            tab.title = "Extensions".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        if with_view {
            state
                .browser
                .set_view(tab, Some(solene_core::ViewId::new(5)));
        }
        assert!(state.apply_extensions_state_json(&sample_state_json()));
        state.extensions.started = false;
        let _ = take_commands(&commands);
        (state, commands)
    }

    fn focus_key(rt: &mut Runtime<Shell>) -> Option<String> {
        rt.elements()
            .into_iter()
            .find(|element| element.focused)
            .and_then(|element| element.key)
    }

    #[test]
    fn manager_page_renders_all_sections_in_all_themes() {
        for (theme, mode) in [
            ("neutral", AppearanceMode::Light),
            ("neutral", AppearanceMode::Dark),
            ("wavestorm", AppearanceMode::Dark),
        ] {
            let (mut state, _commands) = manager_state(false);
            state.config.appearance.theme = theme.to_string();
            state.config.appearance.mode = mode;
            let mut rt = runtime(state);
            rt.frame(0.0);
            for key in [
                "extensions-page",
                "extensions-heading",
                "extensions-refresh",
                "extensions-limits",
                "extensions-install-section",
                "extensions-install-path",
                "extensions-install-submit",
                "extensions-developer-section",
                "ext-allow-unsigned",
                "extensions-installed-section",
                "extensions-list",
                "extensions-card-0",
                "extensions-card-1",
                "extensions-badge-0",
                "extensions-pin-0",
                "extensions-enable-0",
                "extensions-remove-0",
                "extensions-private-0",
                "extensions-options-0",
                "extensions-status-0",
                "extensions-load-error-1",
            ] {
                assert!(
                    rt.find(key).is_some(),
                    "theme {theme}/{mode:?} missing {key}"
                );
            }
            let tree = rt.accessibility_tree();
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.author_id() == Some("extensions-heading") && node.label() == Some("Extensions")
            }));
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.author_id() == Some("extensions-install-path")
                    && node
                        .label()
                        .is_some_and(|label| label.contains("Extension file path"))
            }));
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.author_id() == Some("ext-allow-unsigned")
                    && node.label() == Some("Allow unsigned extensions")
            }));
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.author_id() == Some("extensions-card-0")
                    && node
                        .label()
                        .is_some_and(|label| label.contains("Sample Extension"))
            }));
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.label()
                    .is_some_and(|label| label.contains("Block requests"))
            }));
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.label()
                    .is_some_and(|label| label.contains("background service worker"))
            }));
            let issues: Vec<_> = rt
                .a11y_audit_with(&rune::A11yAuditOptions::all())
                .into_iter()
                .filter(|issue| {
                    issue.key.as_deref().is_some_and(|key| {
                        key.starts_with("extensions-") || key.starts_with("ext-")
                    })
                })
                .collect();
            assert!(issues.is_empty(), "theme {theme}/{mode:?}: {issues:#?}");
        }
    }

    #[test]
    fn manager_controls_validate_install_and_send_commands() {
        let (state, commands) = manager_state(true);
        let mut rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 3600.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.on_key = Some(crate::shell::key);
        rt.frame(0.0);
        let _ = take_commands(&commands);

        // Empty path shows an inline error and does not send ExtensionInstall.
        rt.click("extensions-install-submit");
        rt.frame(0.0);
        assert!(rt.find("extensions-install-error").is_some());
        assert!(
            !take_commands(&commands)
                .iter()
                .any(|command| matches!(command, EngineCommand::ExtensionInstall { .. }))
        );

        rt.update(|s, _| {
            s.extensions.install_path.text = "/tmp/sample.xpi".to_string();
            s.extensions.install_error = None;
        });
        rt.frame(0.0);
        rt.click("extensions-install-submit");
        rt.frame(0.0);
        assert!(rt.find("extensions-install-status").is_some());
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionInstall { path, .. } if path == "/tmp/sample.xpi"
        )));

        rt.click("ext-allow-unsigned");
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetAllowUnsigned { enabled: true, .. }
        )));
        assert!(rt.state.extensions.allow_unsigned);
        assert!(rt.find("extensions-unsigned-warning").is_some());

        rt.click("extensions-pin-0");
        rt.frame(0.0);
        rt.click("extensions-enable-0");
        rt.frame(0.0);
        rt.click("extensions-private-0");
        rt.frame(0.0);
        rt.click("extensions-options-0");
        rt.frame(0.0);
        rt.click("extensions-remove-0");
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetPinned { extension_id, pinned: false, .. }
                if extension_id == "sample@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetEnabled { extension_id, enabled: false, .. }
                if extension_id == "sample@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetPrivateAllowed { extension_id, allowed: true, .. }
                if extension_id == "sample@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionOpenOptions { extension_id, view_id, .. }
                if extension_id == "sample@example"
                    && *view_id == solene_core::ViewId::new(5)
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionRemove { extension_id, .. }
                if extension_id == "sample@example"
        )));

        // Refresh sends ExtensionsList.
        let _ = take_commands(&commands);
        rt.click("extensions-refresh");
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(
            sent.iter()
                .any(|command| matches!(command, EngineCommand::ExtensionsList { .. }))
        );
    }

    #[test]
    fn install_modal_focuses_cancel_warns_unsigned_and_answers() {
        let (mut state, commands, _events) = fake_state();
        let install_json = r#"{
            "is_update": false,
            "title": "Example Extension",
            "version_line": "1.0.0",
            "intro": "This extension can read all pages.",
            "groups": [{"heading": "Permissions", "lines": ["Read all pages"]}],
            "kept_groups": [],
            "notice": "",
            "is_signed": false,
            "is_reapproval": false,
            "replaces_folder_copy": false
        }"#;
        assert!(state.on_extension_install_prompt(9, install_json.to_string()));
        let mut rt = runtime(state);
        rt.frame(0.0);
        rt.frame(0.0);
        for key in [
            "ext-install-scrim",
            "ext-install-card",
            "ext-install-title",
            "ext-install-unsigned-warning",
            "ext-install-cancel",
            "ext-install-accept",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        assert_eq!(focus_key(&mut rt).as_deref(), Some("ext-install-cancel"));
        let tree = rt.accessibility_tree();
        let card = tree
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some("ext-install-card"))
            .map(|(_, node)| node)
            .expect("install card in a11y tree");
        assert_eq!(format!("{:?}", card.role()), "AlertDialog");
        assert!(
            card.label()
                .is_some_and(|label| label.contains("Example Extension"))
        );
        let _ = take_commands(&commands);

        rt.click("ext-install-accept");
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerExtensionInstall {
                prompt_id: 9,
                accept: true,
                ..
            }
        )));
        assert!(rt.state.extensions.install_prompt.is_none());
        assert!(rt.find("ext-install-card").is_none());

        // Escape cancels the prompt safely.
        assert!(
            rt.state
                .on_extension_install_prompt(10, install_json.to_string())
        );
        rt.frame(0.0);
        rt.frame(0.0);
        assert_eq!(focus_key(&mut rt).as_deref(), Some("ext-install-cancel"));
        let _ = take_commands(&commands);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerExtensionInstall {
                prompt_id: 10,
                accept: false,
                ..
            }
        )));
        assert!(rt.state.extensions.install_prompt.is_none());
    }

    #[test]
    fn permission_modal_denies_safely_and_answers_allow() {
        let (mut state, commands, _events) = fake_state();
        let permission_json = r#"{
            "title": "Sample wants new permissions",
            "intro": "These permissions are needed.",
            "groups": [{"heading": "New", "lines": ["Read all pages"]}]
        }"#;
        assert!(state.on_extension_permission_prompt(20, permission_json.to_string()));
        let mut rt = runtime(state);
        rt.frame(0.0);
        rt.frame(0.0);
        for key in [
            "ext-perm-scrim",
            "ext-perm-card",
            "ext-perm-deny",
            "ext-perm-allow",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        assert_eq!(focus_key(&mut rt).as_deref(), Some("ext-perm-deny"));
        let tree = rt.accessibility_tree();
        let card = tree
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some("ext-perm-card"))
            .map(|(_, node)| node)
            .expect("permission card");
        assert_eq!(format!("{:?}", card.role()), "AlertDialog");
        let _ = take_commands(&commands);

        // Escape denies.
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerExtensionPermission {
                prompt_id: 20,
                accept: false,
                ..
            }
        )));
        assert!(rt.state.extensions.permission_prompt.is_none());

        assert!(
            rt.state
                .on_extension_permission_prompt(21, permission_json.to_string())
        );
        rt.frame(0.0);
        rt.frame(0.0);
        let _ = take_commands(&commands);
        rt.click("ext-perm-allow");
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerExtensionPermission {
                prompt_id: 21,
                accept: true,
                ..
            }
        )));
        assert!(rt.state.extensions.permission_prompt.is_none());
    }

    #[test]
    fn extension_notice_is_dismissible_without_hiding_page_chrome() {
        let (mut state, _commands, _events) = fake_state();
        state.on_extension_notice(
            "Update available".to_string(),
            "Sample Extension 1.3 is ready.".to_string(),
        );
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("ext-notice").is_some());
        assert!(rt.find("ext-notice-dismiss").is_some());
        assert!(rt.find("page-card").is_some());
        assert!(rt.find("toolbar").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("ext-notice")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Sample Extension 1.3"))
        }));
        rt.click("ext-notice-dismiss");
        rt.frame(0.0);
        assert!(rt.state.extensions.notice.is_none());
        assert!(rt.find("ext-notice").is_none());
    }

    #[test]
    fn toolbar_actions_render_badges_and_send_click_action() {
        let (mut state, commands, _events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        if let Some(tab) = state.browser.tab_mut(tab) {
            tab.url = "https://example.com/".to_string();
            tab.title = "Example Domain".to_string();
            tab.navigation.load = LoadState::Loaded;
        }
        state
            .browser
            .set_view(tab, Some(solene_core::ViewId::new(11)));
        assert!(state.apply_extensions_state_json(&sample_state_json()));
        state.extensions.started = false;
        let _ = take_commands(&commands);
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("tb-ext-action-0").is_some());
        assert!(rt.find("tb-ext-badge-0").is_some());
        let tree = rt.accessibility_tree();
        let action = tree
            .nodes
            .iter()
            .find(|(_, node)| node.author_id() == Some("tb-ext-action-0"))
            .map(|(_, node)| node)
            .expect("toolbar extension action");
        assert_eq!(format!("{:?}", action.role()), "Button");
        assert!(
            action
                .label()
                .is_some_and(|label| label.contains("Sample") && label.contains("7"))
        );
        rt.click("tb-ext-action-0");
        rt.frame(0.0);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionClickAction { view_id, extension_id, .. }
                if *view_id == solene_core::ViewId::new(11)
                    && extension_id == "sample@example"
        )));

        // Without an active view, clicking shows a notice instead.
        let (mut state, commands, _events) = fake_state();
        assert!(state.apply_extensions_state_json(&sample_state_json()));
        state.extensions.started = false;
        let _ = take_commands(&commands);
        let mut rt = runtime(state);
        rt.frame(0.0);
        rt.click("tb-ext-action-0");
        rt.frame(0.0);
        assert!(rt.find("ext-notice").is_some());
        assert!(
            !take_commands(&commands)
                .iter()
                .any(|command| matches!(command, EngineCommand::ExtensionClickAction { .. }))
        );
    }

    #[test]
    fn extensions_menu_lists_installed_extensions() {
        let (mut state, _commands, _events) = fake_state();
        assert!(state.apply_extensions_state_json(&sample_state_json()));
        state.extensions.started = false;
        state.menu = Some(crate::state::MenuKind::Extensions);
        let mut rt = runtime(state);
        rt.frame(0.0);
        assert!(rt.find("extensions-item-install").is_some());
        assert!(rt.find("extensions-item-manage").is_some());
        assert!(rt.find("extensions-item-ext-0").is_some());
        assert!(rt.find("extensions-item-ext-1").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("extensions-item-ext-0")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Sample Extension"))
        }));
    }
}
