//! Settings page (`solene://settings`): appearance, layout, toolbar, search,
//! shortcuts and about information. Every edit saves to `solene.toml` through
//! `ConfigStore::save_config`, which keeps comments and reports errors inline.

use rune::{Color, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text, text_input};
use solene_core::actions::ACTIONS;
use solene_core::{
    AddressBarLayout, AddressShows, AppearanceMode, Density, SidebarSide, TabState, TabsLayout,
    action_label,
};

use crate::icons::TRIANGLE_ALERT;
use crate::state::{
    BUILTIN_THEMES, LayoutPreset, SEARCH_ENGINES, State, TOOLBAR_ITEMS, ToolbarSide,
    search_engine_label, toolbar_available_items, toolbar_item_label,
};
use crate::theme::{ACCENTS, ThemeTokens};
use crate::view::widgets::{focus_border, input_font, radius_for, sp, ui_font, ui_label, ui_text};

fn page_padding(density: Density, spacing: f32) -> f32 {
    (match density {
        Density::Compact => 18.0,
        Density::Normal => 28.0,
        Density::Roomy => 38.0,
    }) * spacing
}

fn settings_section(
    key: &'static str,
    title: &'static str,
    description: &'static str,
    t: &ThemeTokens,
) -> El {
    col()
        .key(key)
        .role("region")
        .label(title)
        .w_full()
        .gap(sp(t, 10.0))
        .padding(sp(t, 16.0))
        .radius(t.radius_card)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .child(
            col()
                .w_full()
                .gap(sp(t, 2.0))
                .child(
                    ui_text(title, t, 17.0, 650.0, t.text)
                        .key(format!("{key}-heading"))
                        .role("heading")
                        .label(title),
                )
                .child(
                    text(ui_label(description, t))
                        .font(ui_font(t, 11.5, 400.0))
                        .color(t.text_muted)
                        .wrap()
                        .a11y_hidden(),
                ),
        )
}

fn group_label(label: &str, t: &ThemeTokens) -> El {
    ui_text(label.to_string(), t, 12.5, 600.0, t.text_secondary)
        .w_full()
        .a11y_hidden()
}

fn info_row(key: &'static str, label: &str, value: String, t: &ThemeTokens) -> El {
    row()
        .key(key)
        .role("group")
        .label(format!("{label}: {value}"))
        .w_full()
        .gap(12.0)
        .py(4.0)
        .child(
            ui_text(label.to_string(), t, 12.0, 500.0, t.text_muted)
                .w(130.0)
                .a11y_hidden(),
        )
        .child(
            text(value)
                .font(ui_font(t, 12.0, 450.0))
                .color(t.text)
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .a11y_hidden(),
        )
}

fn banner(key: &'static str, message: &str, error: bool, t: &ThemeTokens) -> El {
    let color = if error { t.danger } else { t.text_secondary };
    let fill = if error {
        t.accent_soft
    } else {
        t.control_hover
    };
    let mut row = row()
        .key(key)
        .role(if error { "alert" } else { "status" })
        .label(message.to_string())
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .center_y()
        .radius(t.radius_button)
        .fill(fill);
    if error {
        row = row.child(icon(&TRIANGLE_ALERT, 14.0).color(t.danger).a11y_hidden());
    }
    row.child(
        text(message.to_string())
            .font(ui_font(t, 12.5, 500.0))
            .color(color)
            .grow(1.0)
            .min_w(0.0)
            .wrap()
            .a11y_hidden(),
    )
}

fn radio_dot(selected: bool, t: &ThemeTokens) -> El {
    let mut dot = el()
        .size(16.0, 16.0)
        .center()
        .radius(8.0)
        .border(1.5, if selected { t.accent } else { t.text_muted })
        .a11y_hidden();
    if selected {
        dot = dot.child(el().size(7.0, 7.0).radius(4.0).fill(t.accent).a11y_hidden());
    }
    dot
}

fn choice_option(
    key: String,
    label: impl Into<String>,
    description: Option<String>,
    selected: bool,
    leading: El,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let label = label.into();
    let mut option = row()
        .key(key)
        .role("radio")
        .label(label.clone())
        .checked(selected)
        .w_full()
        .min_h(30.0)
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius_button)
        .fill(if selected {
            t.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .hover(if selected {
            t.accent_soft
        } else {
            t.control_hover
        })
        .press(t.control_pressed)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_press(s, tx)
        }));
    if selected && t.gradient_start != t.gradient_end {
        let alpha = if t.dark { 0.24 } else { 0.16 };
        option = option
            .linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [
                    (0.0, t.gradient_start.alpha(alpha)),
                    (1.0, t.gradient_end.alpha(alpha)),
                ],
            )
            .border(1.0, t.accent.alpha(0.4));
    }
    if let Some(description) = description {
        option = option.description(description);
    }
    option.child(leading.a11y_hidden()).child(
        ui_text(label, t, 13.0, if selected { 600.0 } else { 500.0 }, t.text)
            .grow(1.0)
            .min_w(0.0)
            .truncate()
            .a11y_hidden(),
    )
}

fn radio_option(
    key: String,
    label: impl Into<String>,
    description: Option<String>,
    selected: bool,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let leading = radio_dot(selected, t);
    choice_option(key, label, description, selected, leading, t, on_press)
}

fn accent_option(
    id: &'static str,
    label: &'static str,
    selected: bool,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let mut preview = t.clone();
    preview.apply_accent(id);
    let swatch = el()
        .size(16.0, 16.0)
        .radius(if t.square { 0.0 } else { 8.0 })
        .fill(preview.accent)
        .border(1.0, t.divider);
    choice_option(
        format!("settings-accent-{id}"),
        format!("{label} accent"),
        Some(format!("Built-in {label} accent colours")),
        selected,
        swatch,
        t,
        on_press,
    )
}

fn switch_option(
    key: &'static str,
    label: &'static str,
    description: &'static str,
    checked: bool,
    t: &ThemeTokens,
    on_toggle: impl Fn(&mut State, bool, &mut Tx) + 'static,
) -> El {
    let mut track = row()
        .size(34.0, 20.0)
        .radius(10.0)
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
        .radius(7.0)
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
        .min_h(30.0)
        .px(8.0)
        .py(4.0)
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
                .child(
                    ui_text(label, t, 12.5, 550.0, t.text)
                        .truncate()
                        .a11y_hidden(),
                )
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

#[allow(clippy::too_many_arguments)]
fn chip_button(
    key: impl Into<String>,
    visual: impl Into<String>,
    accessible: impl Into<String>,
    description: Option<String>,
    enabled: bool,
    primary: bool,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let visual = visual.into();
    let accessible = accessible.into();
    let fill = if primary { t.accent } else { t.control_hover };
    let hover = if primary {
        t.accent.alpha(0.9)
    } else if enabled {
        t.control_pressed
    } else {
        Color::TRANSPARENT
    };
    let press = if primary {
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
        .key(key)
        .role("button")
        .label(accessible)
        .h(30.0)
        .px(11.0)
        .gap(6.0)
        .center_y()
        .radius(t.radius_button)
        .fill(fill)
        .hover(hover)
        .press(press)
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_press(s, tx)
        }))
        .child(ui_text(visual, t, 12.0, 550.0, text_color).a11y_hidden());
    if let Some(description) = description {
        button = button.description(description);
    }
    button
}

fn settings_button(
    key: &'static str,
    label: &'static str,
    description: &'static str,
    enabled: bool,
    primary: bool,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    chip_button(
        key,
        label,
        label,
        Some(description.to_string()),
        enabled,
        primary,
        t,
        on_press,
    )
}

fn appearance_section(s: &State, t: &ThemeTokens) -> El {
    let config = &s.config;
    let mut section = settings_section(
        "settings-section-appearance",
        "Appearance",
        "Mode, theme, density and accent colour. Themes can also be dropped into the themes folder as data-only TOML files.",
        t,
    );

    let mode_options = vec![
        radio_option(
            "settings-mode-system".to_string(),
            "System",
            Some("Follow the desktop light/dark preference".to_string()),
            config.appearance.mode == AppearanceMode::System,
            t,
            |s, _tx| {
                let _ = s.set_appearance_mode(AppearanceMode::System);
            },
        ),
        radio_option(
            "settings-mode-light".to_string(),
            "Light",
            None,
            config.appearance.mode == AppearanceMode::Light,
            t,
            |s, _tx| {
                let _ = s.set_appearance_mode(AppearanceMode::Light);
            },
        ),
        radio_option(
            "settings-mode-dark".to_string(),
            "Dark",
            None,
            config.appearance.mode == AppearanceMode::Dark,
            t,
            |s, _tx| {
                let _ = s.set_appearance_mode(AppearanceMode::Dark);
            },
        ),
    ];
    section = section.child(
        col()
            .key("settings-mode-group")
            .role("radiogroup")
            .label("Appearance mode")
            .w_full()
            .gap(4.0)
            .child(group_label("Mode", t))
            .children(mode_options),
    );

    let mut theme_options = Vec::new();
    for (id, label) in BUILTIN_THEMES {
        let selected = config.appearance.theme.eq_ignore_ascii_case(id);
        theme_options.push(radio_option(
            format!("settings-theme-{id}"),
            *label,
            Some(format!("Built-in {label} theme")),
            selected,
            t,
            move |s, _tx| {
                let _ = s.set_theme_choice(id);
            },
        ));
    }
    let mut custom_themes = s.settings.themes.clone();
    let current = config.appearance.theme.as_str();
    if !current.is_empty()
        && !BUILTIN_THEMES
            .iter()
            .any(|(id, _)| id.eq_ignore_ascii_case(current))
        && !custom_themes.iter().any(|name| name == current)
    {
        custom_themes.push(current.to_string());
    }
    for name in custom_themes {
        let selected = current == name;
        let display = name.clone();
        let filename = format!("{name}.toml");
        theme_options.push(radio_option(
            format!("settings-theme-{name}"),
            display,
            Some(format!(
                "Custom theme from {}",
                s.config_store.themes_dir().join(&filename).display()
            )),
            selected,
            t,
            move |s, _tx| {
                let _ = s.set_theme_choice(&name);
            },
        ));
    }
    let themes_refresh = chip_button(
        "settings-themes-refresh",
        "Refresh themes",
        "Refresh themes",
        Some("Re-scan the themes folder and reload the selected theme file".to_string()),
        true,
        false,
        t,
        |s, _tx| {
            let _ = s.refresh_themes_from_disk();
        },
    );
    let theme_dir_text = format!("Themes folder: {}", s.config_store.themes_dir().display());
    section = section.child(
        col()
            .key("settings-theme-group")
            .role("radiogroup")
            .label("Theme")
            .w_full()
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(group_label("Theme", t).grow(1.0))
                    .child(themes_refresh),
            )
            .children(theme_options)
            .child(
                text(theme_dir_text)
                    .font(ui_font(t, 11.0, 400.0))
                    .color(t.text_muted)
                    .key("settings-themes-dir")
                    .role("note")
                    .truncate(),
            ),
    );

    let density_options = vec![
        radio_option(
            "settings-density-compact".to_string(),
            "Compact",
            Some("Tighter spacing for small windows".to_string()),
            config.appearance.density == Density::Compact,
            t,
            |s, _tx| {
                let _ = s.set_density(Density::Compact);
            },
        ),
        radio_option(
            "settings-density-normal".to_string(),
            "Normal",
            None,
            config.appearance.density == Density::Normal,
            t,
            |s, _tx| {
                let _ = s.set_density(Density::Normal);
            },
        ),
        radio_option(
            "settings-density-roomy".to_string(),
            "Roomy",
            Some("More generous padding".to_string()),
            config.appearance.density == Density::Roomy,
            t,
            |s, _tx| {
                let _ = s.set_density(Density::Roomy);
            },
        ),
    ];
    section = section.child(
        col()
            .key("settings-density-group")
            .role("radiogroup")
            .label("Density")
            .w_full()
            .gap(4.0)
            .child(group_label("Density", t))
            .children(density_options),
    );

    let accent_options: Vec<El> = ACCENTS
        .iter()
        .map(|(id, label)| {
            accent_option(
                id,
                label,
                config.appearance.accent.eq_ignore_ascii_case(id),
                t,
                move |s, _tx| {
                    let _ = s.set_accent(id);
                },
            )
        })
        .collect();
    section = section.child(
        col()
            .key("settings-accent-group")
            .role("radiogroup")
            .label("Accent colour")
            .w_full()
            .gap(4.0)
            .child(group_label("Accent", t))
            .child(row().w_full().gap(4.0).flex_wrap().children(accent_options)),
    );
    section
}

fn slider_control(s: &State, t: &ThemeTokens) -> El {
    let width = s.config.layout.sidebar_width;
    let fraction = ((width as f32 - 160.0) / 200.0).clamp(0.0, 1.0);
    let slider = row()
        .key("settings-sidebar-width")
        .role("slider")
        .label("Sidebar width")
        .description("Between 160 and 360 pixels; snaps back to 200 near the default.")
        .a11y_value(format!("{width} pixels"))
        .range_value(width as f64, 160.0, 360.0)
        .range_step(20.0)
        .w(200.0)
        .h(26.0)
        .radius(radius_for(t, 6.0))
        .fill(t.control_hover)
        .clip_rounded(radius_for(t, 6.0))
        .focusable(true)
        .on_step(crate::shell::on1(
            |s: &mut State, steps: i32, _tx: &mut Tx| {
                let _ = s.adjust_sidebar_width(steps * 20);
            },
        ))
        .on_set_value(crate::shell::on1(
            |s: &mut State, value: f64, _tx: &mut Tx| {
                let _ = s.set_sidebar_width(value.round() as i32);
            },
        ))
        .child(el().w_frac(fraction).h_full().fill(t.accent).a11y_hidden());
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(settings_button(
            "settings-sidebar-width-dec",
            "−",
            "Decrease sidebar width",
            width > 160,
            false,
            t,
            |s, _tx| {
                let _ = s.adjust_sidebar_width(-20);
            },
        ))
        .child(slider)
        .child(
            ui_text(format!("{width} px"), t, 12.0, 500.0, t.text)
                .key("settings-sidebar-width-value")
                .w(58.0)
                .truncate()
                .a11y_hidden(),
        )
        .child(settings_button(
            "settings-sidebar-width-inc",
            "+",
            "Increase sidebar width",
            width < 360,
            false,
            t,
            |s, _tx| {
                let _ = s.adjust_sidebar_width(20);
            },
        ))
}

fn layout_section(s: &State, t: &ThemeTokens) -> El {
    let config = &s.config;
    let mut section = settings_section(
        "settings-section-layout",
        "Layout",
        "Tabs, sidebar placement and width, frameless mode and the page card. Presets set the layout and appearance fields together.",
        t,
    );

    section = section.child(
        row()
            .key("settings-presets")
            .role("group")
            .label("Layout presets")
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .center_y()
            .child(group_label("Presets", t).w(80.0))
            .child(chip_button(
                "settings-preset-classic",
                "Classic (default)",
                "Apply Classic (default) layout preset",
                Some("Vertical tabs, left sidebar, neutral theme and default toolbar".to_string()),
                true,
                true,
                t,
                |s, _tx| {
                    let _ = s.apply_layout_preset(LayoutPreset::Classic);
                },
            ))
            .child(chip_button(
                "settings-preset-wide",
                "Wide horizontal / right sidebar / Wavestorm",
                "Apply Wide horizontal layout preset",
                Some(
                    "Horizontal tabs, right sidebar 320 px wide, fill address bar and Wavestorm theme"
                        .to_string(),
                ),
                true,
                false,
                t,
                |s, _tx| {
                    let _ = s.apply_layout_preset(LayoutPreset::Wide);
                },
            )),
    );

    let tabs_options = vec![
        radio_option(
            "settings-tabs-vertical".to_string(),
            "Vertical",
            Some("Tabs in the sidebar".to_string()),
            config.layout.tabs == TabsLayout::Vertical,
            t,
            |s, _tx| {
                let _ = s.set_tabs_layout(TabsLayout::Vertical);
            },
        ),
        radio_option(
            "settings-tabs-horizontal".to_string(),
            "Horizontal",
            Some("Tabs across the top".to_string()),
            config.layout.tabs == TabsLayout::Horizontal,
            t,
            |s, _tx| {
                let _ = s.set_tabs_layout(TabsLayout::Horizontal);
            },
        ),
    ];
    section = section.child(
        col()
            .key("settings-tabs-group")
            .role("radiogroup")
            .label("Tabs layout")
            .w_full()
            .gap(4.0)
            .child(group_label("Tabs", t))
            .children(tabs_options),
    );

    let side_options = vec![
        radio_option(
            "settings-sidebar-left".to_string(),
            "Left",
            None,
            config.layout.sidebar_side == SidebarSide::Left,
            t,
            |s, _tx| {
                let _ = s.set_sidebar_side(SidebarSide::Left);
            },
        ),
        radio_option(
            "settings-sidebar-right".to_string(),
            "Right",
            None,
            config.layout.sidebar_side == SidebarSide::Right,
            t,
            |s, _tx| {
                let _ = s.set_sidebar_side(SidebarSide::Right);
            },
        ),
    ];
    section = section.child(
        col()
            .key("settings-sidebar-side-group")
            .role("radiogroup")
            .label("Sidebar side")
            .w_full()
            .gap(4.0)
            .child(group_label("Sidebar side", t))
            .child(row().w_full().gap(4.0).flex_wrap().children(side_options)),
    );

    section = section.child(
        col()
            .key("settings-sidebar-width-group")
            .role("group")
            .label("Sidebar width")
            .w_full()
            .gap(4.0)
            .child(group_label("Sidebar width", t))
            .child(slider_control(s, t)),
    );

    section = section
        .child(switch_option(
            "settings-collapsed",
            "Collapsed sidebar",
            "Show only the 44 px icon rail",
            config.layout.collapsed,
            t,
            |s, value, _tx| {
                let _ = s.set_collapsed(value);
            },
        ))
        .child(switch_option(
            "settings-frameless",
            "Frameless mode",
            "Hide chrome until the pointer reaches the window edge",
            config.layout.frameless,
            t,
            |s, value, _tx| {
                let _ = s.set_frameless(value);
            },
        ))
        .child(switch_option(
            "settings-page-card",
            "Page card",
            "Show the page inside a rounded bordered card",
            config.layout.page_card,
            t,
            |s, value, _tx| {
                let _ = s.set_page_card(value);
            },
        ));
    section
}

fn toolbar_list(s: &State, t: &ThemeTokens, side: ToolbarSide) -> El {
    let (title, key_prefix) = match side {
        ToolbarSide::Left => ("Left toolbar", "settings-toolbar-left"),
        ToolbarSide::Right => ("Right toolbar", "settings-toolbar-right"),
    };
    let list = match side {
        ToolbarSide::Left => &s.config.toolbar.left,
        ToolbarSide::Right => &s.config.toolbar.right,
    };
    let mut list_el = col()
        .key(format!("{key_prefix}-list"))
        .role("list")
        .label(format!("{title} buttons"))
        .w_full()
        .gap(4.0);
    if list.is_empty() {
        list_el = list_el.child(
            ui_text(
                format!("No buttons on the {}.", title.to_lowercase()),
                t,
                11.5,
                400.0,
                t.text_muted,
            )
            .a11y_hidden(),
        );
    }
    for (index, item) in list.iter().enumerate() {
        let item: &'static str = TOOLBAR_ITEMS
            .iter()
            .find(|(id, _)| *id == item.as_str())
            .map(|(id, _)| *id)
            .unwrap_or("");
        let display_name = if item.is_empty() {
            list.get(index).cloned().unwrap_or_default()
        } else {
            toolbar_item_label(item).to_string()
        };
        let up_enabled = index > 0;
        let down_enabled = index + 1 < list.len();
        let side_for_closure = side;
        let mut item_row = row()
            .key(format!("{key_prefix}-item-{index}"))
            .role("listitem")
            .label(format!(
                "{display_name}, position {} of {} on the {}",
                index + 1,
                list.len(),
                title.to_lowercase()
            ))
            .description("Reorder or remove this toolbar button")
            .w_full()
            .min_h(32.0)
            .gap(4.0)
            .center_y()
            .padding(4.0)
            .radius(t.radius_button)
            .fill(t.page_bg)
            .border(1.0, t.divider)
            .child(
                ui_text(display_name.clone(), t, 12.5, 500.0, t.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .a11y_hidden(),
            );
        item_row = item_row
            .child(chip_button(
                format!("{key_prefix}-up-{index}"),
                "Up",
                format!("Move {display_name} up"),
                Some(format!(
                    "Move {display_name} earlier in the {}",
                    title.to_lowercase()
                )),
                up_enabled,
                false,
                t,
                move |s, _tx| {
                    let _ = s.toolbar_move(side_for_closure, index, -1);
                },
            ))
            .child(chip_button(
                format!("{key_prefix}-down-{index}"),
                "Down",
                format!("Move {display_name} down"),
                Some(format!(
                    "Move {display_name} later in the {}",
                    title.to_lowercase()
                )),
                down_enabled,
                false,
                t,
                move |s, _tx| {
                    let _ = s.toolbar_move(side_for_closure, index, 1);
                },
            ))
            .child(chip_button(
                format!("{key_prefix}-remove-{index}"),
                "Remove",
                format!("Remove {display_name} from the {}", title.to_lowercase()),
                Some(format!("Remove {display_name} from the toolbar")),
                true,
                false,
                t,
                move |s, _tx| {
                    let _ = s.toolbar_remove(side_for_closure, index);
                },
            ));
        list_el = list_el.child(item_row);
    }

    let available = toolbar_available_items(&s.config);
    let mut add_row = row()
        .key(format!("{key_prefix}-add"))
        .role("group")
        .label(format!("Add buttons to the {}", title.to_lowercase()))
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .center_y()
        .child(group_label("Add", t).w(40.0));
    if available.is_empty() {
        add_row = add_row.child(
            ui_text(
                "All available buttons are in the toolbar.",
                t,
                11.5,
                400.0,
                t.text_muted,
            )
            .a11y_hidden(),
        );
    } else {
        let side_for_closure = side;
        for id in available {
            let label = toolbar_item_label(id);
            add_row = add_row.child(chip_button(
                format!("{key_prefix}-add-{id}"),
                format!("+ {label}"),
                format!("Add {label} to the {}", title.to_lowercase()),
                Some(format!(
                    "Add the {label} button to the {}",
                    title.to_lowercase()
                )),
                true,
                false,
                t,
                move |s, _tx| {
                    let _ = s.toolbar_add(side_for_closure, id);
                },
            ));
        }
    }

    col()
        .key(format!("{key_prefix}-group"))
        .role("group")
        .label(title)
        .w_full()
        .gap(6.0)
        .child(group_label(title, t))
        .child(list_el)
        .child(add_row)
}

fn toolbar_section(s: &State, t: &ThemeTokens) -> El {
    let config = &s.config;
    let address_bar_options = vec![
        radio_option(
            "settings-address-bar-centered".to_string(),
            "Centered",
            Some("Address bar centred at about half the window width".to_string()),
            config.toolbar.address_bar == AddressBarLayout::Centered,
            t,
            |s, _tx| {
                let _ = s.set_address_bar_layout(AddressBarLayout::Centered);
            },
        ),
        radio_option(
            "settings-address-bar-fill".to_string(),
            "Fill",
            Some("Address bar uses the available toolbar space".to_string()),
            config.toolbar.address_bar == AddressBarLayout::Fill,
            t,
            |s, _tx| {
                let _ = s.set_address_bar_layout(AddressBarLayout::Fill);
            },
        ),
    ];
    let shows_options = vec![
        radio_option(
            "settings-address-shows-host".to_string(),
            "Host",
            Some("Show only the host while the address bar is idle".to_string()),
            config.toolbar.address_shows == AddressShows::Host,
            t,
            |s, _tx| {
                let _ = s.set_address_shows(AddressShows::Host);
            },
        ),
        radio_option(
            "settings-address-shows-full".to_string(),
            "Full URL",
            Some("Show the full URL while the address bar is idle".to_string()),
            config.toolbar.address_shows == AddressShows::Full,
            t,
            |s, _tx| {
                let _ = s.set_address_shows(AddressShows::Full);
            },
        ),
    ];
    settings_section(
        "settings-section-toolbar",
        "Toolbar",
        "Choose which buttons appear on each side of the toolbar and how the address bar lays out and displays URLs.",
        t,
    )
    .child(toolbar_list(s, t, ToolbarSide::Left))
    .child(toolbar_list(s, t, ToolbarSide::Right))
    .child(
        col()
            .key("settings-address-bar-group")
            .role("radiogroup")
            .label("Address bar layout")
            .w_full()
            .gap(4.0)
            .child(group_label("Address bar layout", t))
            .child(row().w_full().gap(4.0).flex_wrap().children(address_bar_options)),
    )
    .child(
        col()
            .key("settings-address-shows-group")
            .role("radiogroup")
            .label("Address bar shows")
            .w_full()
            .gap(4.0)
            .child(group_label("Address shows", t))
            .child(row().w_full().gap(4.0).flex_wrap().children(shows_options)),
    )
}

fn search_section(s: &State, t: &ThemeTokens) -> El {
    let config = &s.config;
    let mut engines = Vec::new();
    for (id, label) in SEARCH_ENGINES {
        let selected = config.search.default.eq_ignore_ascii_case(id);
        engines.push(radio_option(
            format!("settings-search-engine-{id}"),
            *label,
            None,
            selected,
            t,
            move |s, _tx| {
                let _ = s.set_search_engine_choice(id);
            },
        ));
    }
    let current_label = search_engine_label(&config.search.default);
    settings_section(
        "settings-section-search",
        "Search",
        "The default search engine used from the address bar, bangs and optional remote suggestions.",
        t,
    )
    .child(
        col()
            .key("settings-search-engine-group")
            .role("radiogroup")
            .label("Default search engine")
            .w_full()
            .gap(4.0)
            .child(group_label(&format!("Default engine (current: {current_label})"), t))
            .children(engines),
    )
    .child(switch_option(
        "settings-search-bangs",
        "Search bangs",
        "Use ! prefixes such as !w for Wikipedia or !gh for GitHub",
        config.search.bangs,
        t,
        |s, value, _tx| {
            let _ = s.set_search_bangs(value);
        },
    ))
    .child(switch_option(
        "settings-search-suggestions",
        "Search suggestions",
        "Privacy: suggestions send what you type to the selected search engine. Off by default.",
        config.search.suggestions,
        t,
        |s, value, _tx| {
            let _ = s.set_search_suggestions(value);
        },
    ))
    .child(
        ui_text(
            "Remote suggestions are off by default and only start after you enable them; local history suggestions never leave the device.",
            t,
            11.5,
            400.0,
            t.text_muted,
        )
        .key("settings-search-suggestions-note")
        .wrap()
        .a11y_hidden(),
    )
}

fn shortcuts_section(s: &State, t: &ThemeTokens) -> El {
    let mut section = settings_section(
        "settings-section-shortcuts",
        "Shortcuts",
        "Edit key chords for the shared action list. Chords use ctrl, alt and shift modifiers plus a key. Changes take effect immediately.",
        t,
    );

    section = section.child(
        row()
            .w_full()
            .gap(8.0)
            .flex_wrap()
            .center_y()
            .child(group_label("Shortcut editor", t).grow(1.0).w(180.0))
            .child(settings_button(
                "settings-shortcut-reset-all",
                "Reset all shortcuts",
                "Reset all shortcuts to defaults",
                true,
                false,
                t,
                |s, _tx| {
                    let _ = s.reset_all_shortcuts();
                },
            )),
    );

    let target_label = s
        .settings
        .shortcut_target
        .as_deref()
        .map(|action| format!("Editing: {}", action_label(action)))
        .unwrap_or_else(|| "Choose an action below to edit its shortcut.".to_string());
    let input_focused = s.focused_key.as_deref() == Some("settings-shortcut-input");
    let input = text_input(
        &s.settings.shortcut_input,
        input_font(t, 13.0, 400.0).lh(24.0),
    )
    .key("settings-shortcut-input")
    .role("textbox")
    .label("Shortcut chord")
    .description("Type modifiers ctrl, alt or shift plus a key, for example ctrl+shift+t, then press Enter or Assign shortcut.")
    .single_line()
    .w_full()
    .h(34.0)
    .px(10.0)
    .radius(t.radius_button)
    .fill(t.address_bg)
    .color(t.address_text)
    .placeholder(ui_label("ctrl+shift+t", t), t.address_placeholder)
    .on_edit(crate::shell::edit(|s: &mut State| &mut s.settings.shortcut_input))
    .on_input_change(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
        s.clear_shortcut_feedback();
    }))
    .on_input_key(crate::shell::on_key(|s: &mut State, ev: &KeyEvent, _tx: &mut Tx| match ev.key {
        Key::Escape => {
            s.clear_shortcut_feedback();
            true
        }
        _ => false,
    }))
    .on_submit(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
        let _ = s.assign_shortcut();
    }));
    let input = focus_border(input, t, input_focused, Some(t.address_border));

    let save_button = chip_button(
        "settings-shortcut-save",
        "Assign shortcut",
        "Assign shortcut",
        Some("Validate the typed chord and assign it to the selected action".to_string()),
        s.settings.shortcut_target.is_some(),
        true,
        t,
        |s, _tx| {
            let _ = s.assign_shortcut();
        },
    );

    let mut editor = col()
        .key("settings-shortcut-editor")
        .role("group")
        .label("Shortcut editor")
        .w_full()
        .gap(6.0)
        .child(
            ui_text(target_label.clone(), t, 12.5, 550.0, t.text)
                .key("settings-shortcut-target")
                .role("status")
                .label(target_label)
                .truncate(),
        )
        .child(input)
        .child(row().w_full().gap(8.0).center_y().child(save_button));
    if let Some(conflict) = &s.settings.shortcut_conflict {
        let message = s.settings.shortcut_error.clone().unwrap_or_else(|| {
            format!(
                "{} is already bound to {}. Choose Replace or Cancel.",
                solene_core::keys::chord_label(&conflict.chord),
                action_label(&conflict.other_action)
            )
        });
        editor = editor.child(
            col()
                .key("settings-shortcut-conflict")
                .role("alert")
                .label(message.clone())
                .w_full()
                .gap(6.0)
                .padding(10.0)
                .radius(t.radius_button)
                .fill(t.accent_soft)
                .child(
                    text(message)
                        .font(ui_font(t, 12.0, 500.0))
                        .color(t.danger)
                        .wrap()
                        .a11y_hidden(),
                )
                .child(
                    row()
                        .gap(8.0)
                        .flex_wrap()
                        .child(settings_button(
                            "settings-shortcut-replace",
                            "Replace",
                            "Replace the existing shortcut binding",
                            true,
                            true,
                            t,
                            |s, _tx| {
                                let _ = s.replace_shortcut_conflict();
                            },
                        ))
                        .child(settings_button(
                            "settings-shortcut-cancel",
                            "Cancel",
                            "Cancel replacing the existing shortcut",
                            true,
                            false,
                            t,
                            |s, _tx| {
                                s.cancel_shortcut_conflict();
                            },
                        )),
                ),
        );
    } else if let Some(error) = &s.settings.shortcut_error {
        editor = editor.child(banner("settings-shortcut-error", error, true, t));
    }
    section = section.child(editor);

    let mut list = col()
        .key("settings-shortcut-list")
        .role("list")
        .label("Actions and shortcuts")
        .w_full()
        .gap(2.0);
    for spec in ACTIONS {
        let bindings = solene_core::keys::chords_for(&s.config, spec.id);
        let binding_text = if bindings.is_empty() {
            "Not bound".to_string()
        } else {
            bindings
                .iter()
                .map(|chord| solene_core::keys::chord_label(chord))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let selected = s.settings.shortcut_target.as_deref() == Some(spec.id);
        let action_id = spec.id;
        list = list.child(
            row()
                .key(format!("settings-shortcut-row-{}", spec.id))
                .role("listitem")
                .label(format!("{}: {}", spec.label, binding_text))
                .w_full()
                .min_h(34.0)
                .gap(6.0)
                .px(6.0)
                .py(3.0)
                .center_y()
                .radius(t.radius_button)
                .fill(if selected {
                    t.accent_soft
                } else {
                    Color::TRANSPARENT
                })
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            ui_text(spec.label, t, 12.5, 550.0, t.text)
                                .truncate()
                                .a11y_hidden(),
                        )
                        .child(
                            text(ui_label(binding_text, t))
                                .font(ui_font(t, 11.0, 400.0))
                                .color(if bindings.is_empty() {
                                    t.text_muted
                                } else {
                                    t.text_secondary
                                })
                                .truncate()
                                .a11y_hidden(),
                        ),
                )
                .child(chip_button(
                    format!("settings-shortcut-edit-{}", spec.id),
                    "Edit",
                    format!("Edit shortcut for {}", spec.label),
                    Some(format!(
                        "Choose {} and put its current chord in the shortcut editor",
                        spec.label
                    )),
                    true,
                    false,
                    t,
                    move |s, tx| {
                        s.select_shortcut_action(action_id);
                        tx.focus("settings-shortcut-input", true);
                    },
                ))
                .child(chip_button(
                    format!("settings-shortcut-reset-{}", spec.id),
                    "Reset",
                    format!("Reset {} to its default shortcut", spec.label),
                    Some(format!("Restore the default shortcut for {}", spec.label)),
                    true,
                    false,
                    t,
                    move |s, _tx| {
                        let _ = s.reset_shortcut(action_id);
                    },
                )),
        );
    }
    section.child(list)
}

fn about_section(s: &State, t: &ThemeTokens) -> El {
    let config_path = s.config_store.path().display().to_string();
    let capabilities = s.engine.capabilities();
    let engine_text = format!(
        "CPU frames: {} · dma-buf frames: {} · Popups: {} · Crash events: {}",
        if capabilities.cpu_frames { "yes" } else { "no" },
        if capabilities.dmabuf_frames {
            "yes"
        } else {
            "no"
        },
        if capabilities.popups { "yes" } else { "no" },
        if capabilities.crash_events {
            "yes"
        } else {
            "no"
        },
    );
    let resolved = s.tokens(false);
    let theme_name = s.config.appearance.theme.clone();
    let theme_text = format!(
        "{} (resolved: {}, spacing {:.2})",
        theme_name, resolved.name, resolved.spacing
    );
    let version = format!("Solene {}", env!("CARGO_PKG_VERSION"));
    let mut section = settings_section(
        "settings-section-about",
        "About",
        "Where settings live and basic build information. Everything here is data in solene.toml and the themes folder.",
        t,
    );
    section = section
        .child(info_row(
            "settings-config-path",
            "Settings file",
            config_path.clone(),
            t,
        ))
        .child(info_row("settings-about-version", "Version", version, t))
        .child(info_row("settings-about-engine", "Engine", engine_text, t))
        .child(info_row("settings-about-theme", "Theme", theme_text, t))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .child(settings_button(
                    "settings-reload",
                    "Reload from file",
                    "Reload solene.toml from disk",
                    true,
                    false,
                    t,
                    |s, _tx| {
                        let _ = s.reload_config_from_disk();
                    },
                ))
                .child(
                    ui_text(
                        "Invalid files keep the last good settings and show the line number above.",
                        t,
                        11.5,
                        400.0,
                        t.text_muted,
                    )
                    .wrap()
                    .a11y_hidden(),
                ),
        );
    section
}

pub(crate) fn settings_page(s: &State, t: &ThemeTokens, _tab: &TabState) -> El {
    let pad = page_padding(s.config.appearance.density, t.spacing);
    let mut page = col()
        .key("settings-page")
        .role("region")
        .label("Settings")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(pad)
        .gap(10.0)
        .child(
            ui_text("Settings", t, 24.0, 650.0, t.text)
                .key("settings-heading")
                .role("heading")
                .label("Settings"),
        );

    let inline_error = s.settings.error.clone().or_else(|| {
        s.config_error
            .as_ref()
            .map(|error| format!("{}: {error}", s.config_store.path().display()))
    });
    if let Some(error) = &inline_error {
        page = page.child(banner("settings-error", error, true, t));
    } else if let Some(status) = &s.settings.status {
        page = page.child(banner("settings-status", status, false, t));
    }
    if let Some(theme_error) = &s.theme_error {
        page = page.child(banner("settings-theme-error", theme_error, true, t));
    }

    let scroll = col()
        .key("settings-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .padding(2.0)
        .scroll(ScrollSpec::default())
        .child(appearance_section(s, t))
        .child(layout_section(s, t))
        .child(toolbar_section(s, t))
        .child(search_section(s, t))
        .child(shortcuts_section(s, t))
        .child(about_section(s, t));

    page.child(scroll)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;
    use crate::state::State;
    use rune::{Env, Runtime};
    use solene_core::ConfigStore;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct FakeEngine;

    impl Engine for FakeEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }
        fn send(&self, _command: EngineCommand) -> Result<(), EngineError> {
            Ok(())
        }
        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }
        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}
        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "solene-settings-view-test-{}-{name}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn config_path(&self) -> PathBuf {
            self.path.join("solene.toml")
        }

        fn themes_dir(&self) -> PathBuf {
            self.path.join("themes")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn state_in(dir: &TempDir, contents: &str) -> State {
        let path = dir.config_path();
        std::fs::write(&path, contents).unwrap();
        let mut state = State::new(Box::new(FakeEngine), ConfigStore::new(path));
        state.open_settings_page();
        state
    }

    fn runtime(state: State) -> Runtime<Shell> {
        let mut rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt
    }

    fn tall_runtime(state: State) -> Runtime<Shell> {
        let mut rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 4200.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt
    }

    #[test]
    fn settings_page_renders_all_sections_in_all_themes() {
        for (mode, theme) in [
            (AppearanceMode::Light, "neutral"),
            (AppearanceMode::Dark, "neutral"),
            (AppearanceMode::Dark, "wavestorm"),
        ] {
            let dir = TempDir::new("render");
            let mut state = state_in(&dir, "# settings\n");
            state.config.appearance.mode = mode;
            state.config.appearance.theme = theme.to_string();
            // Make one add-toolbar-button enabled so its accessible name is checked.
            state.config.toolbar.left.retain(|item| item != "sidebar");
            let mut rt = runtime(state);
            rt.frame(0.0);
            rt.frame(0.0);
            assert!(rt.find("settings-page").is_some());
            assert!(rt.find("settings-heading").is_some());
            for key in [
                "settings-section-appearance",
                "settings-section-layout",
                "settings-section-toolbar",
                "settings-section-search",
                "settings-section-shortcuts",
                "settings-section-about",
                "settings-mode-system",
                "settings-mode-light",
                "settings-mode-dark",
                "settings-theme-neutral",
                "settings-theme-wavestorm",
                "settings-themes-refresh",
                "settings-density-normal",
                "settings-accent-sunset",
                "settings-accent-ocean",
                "settings-accent-forest",
                "settings-accent-amethyst",
                "settings-accent-mono",
                "settings-preset-classic",
                "settings-preset-wide",
                "settings-tabs-vertical",
                "settings-tabs-horizontal",
                "settings-sidebar-left",
                "settings-sidebar-right",
                "settings-sidebar-width",
                "settings-sidebar-width-dec",
                "settings-sidebar-width-inc",
                "settings-sidebar-width-value",
                "settings-collapsed",
                "settings-frameless",
                "settings-page-card",
                "settings-toolbar-left-add",
                "settings-toolbar-right-add",
                "settings-address-bar-centered",
                "settings-address-bar-fill",
                "settings-address-shows-host",
                "settings-address-shows-full",
                "settings-search-engine-duckduckgo",
                "settings-search-engine-kagi",
                "settings-search-bangs",
                "settings-search-suggestions",
                "settings-shortcut-input",
                "settings-shortcut-save",
                "settings-shortcut-reset-all",
                "settings-shortcut-edit-tab.new",
                "settings-shortcut-reset-tab.close",
                "settings-config-path",
                "settings-about-version",
                "settings-about-engine",
                "settings-reload",
            ] {
                assert!(rt.find(key).is_some(), "{theme}/{mode:?}: missing {key}");
            }
            let tree = rt.accessibility_tree();
            for key in [
                "settings-heading",
                "settings-mode-system",
                "settings-theme-wavestorm",
                "settings-themes-refresh",
                "settings-accent-ocean",
                "settings-sidebar-width",
                "settings-collapsed",
                "settings-toolbar-left-remove-0",
                "settings-toolbar-left-add-sidebar",
                "settings-search-engine-kagi",
                "settings-search-suggestions",
                "settings-shortcut-input",
                "settings-shortcut-edit-tab.new",
                "settings-shortcut-save",
                "settings-reload",
                "settings-config-path",
            ] {
                let named = tree.nodes.iter().any(|(_, node)| {
                    node.author_id() == Some(key)
                        && node.label().is_some_and(|label| !label.is_empty())
                });
                assert!(named, "{theme}/{mode:?}: missing accessible name for {key}");
            }
            let issues: Vec<_> = rt
                .a11y_audit_with(&rune::A11yAuditOptions::all())
                .into_iter()
                .filter(|issue| {
                    issue
                        .key
                        .as_deref()
                        .is_some_and(|key| key.starts_with("settings-"))
                })
                .collect();
            assert!(issues.is_empty(), "{theme}/{mode:?}: {issues:#?}");
        }
    }

    #[test]
    fn settings_page_scrolls_at_small_size() {
        let dir = TempDir::new("small");
        let state = state_in(&dir, "");
        let mut rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (720.0, 480.0),
            Env::new(true, 1.0),
        );
        rt.poll = Some(crate::shell::poll);
        rt.frame(0.0);
        assert!(rt.find("settings-page").is_some());
        assert!(rt.find("settings-scroll").is_some());
    }

    #[test]
    fn clicking_controls_saves_config_preserving_comments_and_survives_reload() {
        let dir = TempDir::new("click-save");
        let initial = r#"# my precious comment
[layout]
sidebar_width = 240 # keep width comment
[appearance]
mode = "light" # keep mode comment
"#;
        let state = state_in(&dir, initial);
        let mut rt = tall_runtime(state);
        rt.frame(0.0);

        rt.click("settings-tabs-horizontal");
        rt.frame(0.0);
        assert_eq!(rt.state.config.layout.tabs, TabsLayout::Horizontal);

        rt.click("settings-sidebar-right");
        rt.frame(0.0);
        assert_eq!(rt.state.config.layout.sidebar_side, SidebarSide::Right);

        rt.click("settings-accent-ocean");
        rt.frame(0.0);
        assert_eq!(rt.state.config.appearance.accent, "ocean");

        rt.click("settings-theme-wavestorm");
        rt.frame(0.0);
        assert_eq!(rt.state.config.appearance.theme, "wavestorm");

        rt.click("settings-density-roomy");
        rt.frame(0.0);
        assert_eq!(rt.state.config.appearance.density, Density::Roomy);

        rt.click("settings-mode-dark");
        rt.frame(0.0);
        assert_eq!(rt.state.config.appearance.mode, AppearanceMode::Dark);

        rt.click("settings-page-card");
        rt.frame(0.0);
        assert!(!rt.state.config.layout.page_card);

        rt.click("settings-collapsed");
        rt.frame(0.0);
        assert!(rt.state.config.layout.collapsed);

        rt.click("settings-sidebar-width-inc");
        rt.frame(0.0);
        assert_eq!(rt.state.config.layout.sidebar_width, 260);

        let saved = std::fs::read_to_string(dir.config_path()).unwrap();
        assert!(saved.contains("# my precious comment"), "{saved}");
        assert!(saved.contains("# keep width comment"), "{saved}");
        assert!(saved.contains("# keep mode comment"), "{saved}");
        assert!(saved.contains("tabs = \"horizontal\""), "{saved}");
        assert!(saved.contains("sidebar_side = \"right\""), "{saved}");
        assert!(saved.contains("accent = \"ocean\""), "{saved}");
        assert!(saved.contains("theme = \"wavestorm\""), "{saved}");
        assert!(saved.contains("density = \"roomy\""), "{saved}");
        let reloaded = ConfigStore::new(dir.config_path());
        assert_eq!(reloaded.config(), &rt.state.config);
        assert!(reloaded.last_error().is_none());
    }

    #[test]
    fn toolbar_and_search_controls_save_live() {
        let dir = TempDir::new("toolbar-search");
        let mut state = state_in(&dir, "");
        state.config.appearance.density = Density::Normal;
        // Fresh state from disk for clicks.
        let state = state_in(&dir, "");
        let mut rt = tall_runtime(state);
        rt.frame(0.0);
        // Add sidebar to right after removing it from left.
        rt.click("settings-toolbar-left-remove-0");
        rt.frame(0.0);
        assert_eq!(
            rt.state.config.toolbar.left,
            vec!["back", "forward", "reload"]
        );
        rt.click("settings-toolbar-right-add-sidebar");
        rt.frame(0.0);
        assert_eq!(
            rt.state.config.toolbar.right,
            vec!["extensions", "downloads", "menu", "sidebar"]
        );
        rt.click("settings-toolbar-right-up-3");
        rt.frame(0.0);
        assert_eq!(
            rt.state.config.toolbar.right,
            vec!["extensions", "downloads", "sidebar", "menu"]
        );
        rt.click("settings-address-bar-fill");
        rt.frame(0.0);
        assert_eq!(rt.state.config.toolbar.address_bar, AddressBarLayout::Fill);
        rt.click("settings-address-shows-full");
        rt.frame(0.0);
        assert_eq!(rt.state.config.toolbar.address_shows, AddressShows::Full);
        rt.click("settings-search-engine-kagi");
        rt.frame(0.0);
        assert_eq!(rt.state.config.search.default, "kagi");
        rt.click("settings-search-bangs");
        rt.frame(0.0);
        assert!(!rt.state.config.search.bangs);
        rt.click("settings-search-suggestions");
        rt.frame(0.0);
        assert!(rt.state.config.search.suggestions);
        let reloaded = ConfigStore::new(dir.config_path());
        assert_eq!(reloaded.config(), &rt.state.config);
    }

    #[test]
    fn shortcuts_ui_conflict_requires_replace_or_cancel() {
        let dir = TempDir::new("shortcut-ui");
        let state = state_in(&dir, "# shortcuts\n");
        let mut rt = tall_runtime(state);
        rt.frame(0.0);
        let before = rt.state.config.clone();

        rt.click("settings-shortcut-edit-tab.new");
        rt.frame(0.0);
        assert_eq!(
            rt.state.settings.shortcut_target.as_deref(),
            Some("tab.new")
        );
        assert_eq!(rt.state.settings.shortcut_input.text, "ctrl+t");

        // Type an invalid chord: config unchanged, error shown.
        rt.state.settings.shortcut_input.text.clear();
        rt.update(|s, _| {
            s.settings.shortcut_input.text = "ctrl+shift".to_string();
        });
        rt.click("settings-shortcut-save");
        rt.frame(0.0);
        assert_eq!(rt.state.config, before);
        assert!(rt.state.settings.shortcut_error.is_some());
        assert!(rt.find("settings-shortcut-error").is_some());

        // Type ctrl+w which conflicts with the default Close tab binding.
        rt.update(|s, _| {
            s.settings.shortcut_input.text = "ctrl+w".to_string();
        });
        rt.click("settings-shortcut-save");
        rt.frame(0.0);
        assert_eq!(rt.state.config, before);
        assert!(rt.find("settings-shortcut-conflict").is_some());
        assert!(rt.find("settings-shortcut-error").is_none());
        let tree = rt.accessibility_tree();
        let conflict_message = tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("settings-shortcut-conflict")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Close tab") && label.contains("Ctrl+W"))
        });
        assert!(
            conflict_message,
            "conflict text should name Close tab and Ctrl+W"
        );
        assert!(rt.find("settings-shortcut-replace").is_some());
        assert!(rt.find("settings-shortcut-cancel").is_some());

        // Cancel keeps the config unchanged.
        rt.click("settings-shortcut-cancel");
        rt.frame(0.0);
        assert_eq!(rt.state.config, before);
        assert!(rt.find("settings-shortcut-conflict").is_none());

        // Conflict again and Replace updates the binding and saves.
        rt.update(|s, _| {
            s.settings.shortcut_input.text = "ctrl+w".to_string();
        });
        rt.click("settings-shortcut-save");
        rt.frame(0.0);
        assert_eq!(rt.state.config, before);
        rt.click("settings-shortcut-replace");
        rt.frame(0.0);
        assert_eq!(
            rt.state.config.keys.get("ctrl+w").map(String::as_str),
            Some("tab.new")
        );
        assert!(rt.find("settings-shortcut-conflict").is_none());
        let reloaded = ConfigStore::new(dir.config_path());
        assert_eq!(reloaded.config(), &rt.state.config);
        let saved = std::fs::read_to_string(dir.config_path()).unwrap();
        assert!(saved.contains("# shortcuts"));
        assert!(saved.contains("\"ctrl+w\" = \"tab.new\""));
    }

    #[test]
    fn preset_buttons_persist_and_restore_layouts() {
        let dir = TempDir::new("presets-ui");
        let state = state_in(&dir, "# preset comments\n");
        let mut rt = tall_runtime(state);
        rt.frame(0.0);
        rt.click("settings-preset-wide");
        rt.frame(0.0);
        assert_eq!(rt.state.config.layout.tabs, TabsLayout::Horizontal);
        assert_eq!(rt.state.config.layout.sidebar_side, SidebarSide::Right);
        assert_eq!(rt.state.config.layout.sidebar_width, 320);
        assert_eq!(rt.state.config.appearance.theme, "wavestorm");
        let saved = std::fs::read_to_string(dir.config_path()).unwrap();
        assert!(saved.contains("# preset comments"));
        assert!(saved.contains("tabs = \"horizontal\""));
        assert!(saved.contains("theme = \"wavestorm\""));
        let reloaded = ConfigStore::new(dir.config_path());
        assert_eq!(reloaded.config(), &rt.state.config);

        rt.click("settings-preset-classic");
        rt.frame(0.0);
        assert_eq!(rt.state.config.layout, solene_core::LayoutConfig::default());
        assert_eq!(
            rt.state.config.appearance,
            solene_core::AppearanceConfig::default()
        );
        assert_eq!(
            ConfigStore::new(dir.config_path()).config(),
            &rt.state.config
        );
    }

    #[test]
    fn custom_theme_listed_loaded_and_bad_theme_keeps_last_good_with_error() {
        let dir = TempDir::new("custom-theme");
        std::fs::create_dir_all(dir.themes_dir()).unwrap();
        std::fs::write(
            dir.themes_dir().join("midnight.toml"),
            r##"base = "dark"
[colors]
window_bg = "#123456"
accent = "#22aa44"
accent_text = "#000000"
"##,
        )
        .unwrap();
        let initial = "[appearance]\ntheme = \"midnight\"\n";
        let state = state_in(&dir, initial);
        let mut rt = tall_runtime(state);
        // open_settings_page loaded the theme cache and listed custom themes.
        rt.frame(0.0);
        assert!(rt.find("settings-theme-midnight").is_some());
        assert!(rt.state.theme_error.is_none());
        let tokens = rt.state.tokens(false);
        assert_eq!(tokens.name, "midnight");
        assert_eq!(tokens.window_bg, rune::color::hex("#123456").unwrap());
        assert_eq!(tokens.accent, rune::color::hex("#22aa44").unwrap());

        // Valid theme file edit is picked up on config reload polling.
        std::thread::sleep(std::time::Duration::from_millis(25));
        std::fs::write(
            dir.themes_dir().join("midnight.toml"),
            r##"base = "dark"
[colors]
window_bg = "#654321"
"##,
        )
        .unwrap();
        let mut changed = false;
        rt.update(|s, _| {
            changed = s.apply_config_reload(solene_core::ReloadResult::Unchanged);
        });
        assert!(
            changed,
            "theme file mtime change should refresh theme cache"
        );
        rt.frame(0.0);
        assert_eq!(
            rt.state.tokens(false).window_bg,
            rune::color::hex("#654321").unwrap()
        );

        // Broken theme file sets an inline error and keeps the last good theme.
        std::thread::sleep(std::time::Duration::from_millis(25));
        std::fs::write(
            dir.themes_dir().join("midnight.toml"),
            "[colors]\nwindow_bg = \"not-a-color\"\n",
        )
        .unwrap();
        rt.update(|s, _| {
            let _ = s.apply_config_reload(solene_core::ReloadResult::Unchanged);
        });
        rt.frame(0.0);
        let error = rt.state.theme_error.clone().expect("theme error recorded");
        assert!(error.contains("midnight.toml"), "{error}");
        assert!(error.contains("line 2"), "{error}");
        assert!(rt.find("settings-theme-error").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("settings-theme-error")
                && node
                    .label()
                    .is_some_and(|label| label.contains("midnight.toml"))
        }));
        // Last good custom colors are still rendered.
        assert_eq!(
            rt.state.tokens(false).window_bg,
            rune::color::hex("#654321").unwrap()
        );

        // Unknown field is also rejected with a line number.
        std::thread::sleep(std::time::Duration::from_millis(25));
        std::fs::write(
            dir.themes_dir().join("midnight.toml"),
            "base = \"dark\"\n[colors]\nnot_a_color = \"#ffffff\"\n",
        )
        .unwrap();
        rt.update(|s, _| {
            let _ = s.apply_config_reload(solene_core::ReloadResult::Unchanged);
        });
        rt.frame(0.0);
        let error = rt.state.theme_error.clone().expect("theme error");
        assert!(error.contains("line 3"), "{error}");
        assert!(error.contains("not_a_color"), "{error}");

        // Refresh button recovers after fixing the file.
        std::fs::write(
            dir.themes_dir().join("midnight.toml"),
            "[colors]\nwindow_bg = \"#abcdef\"\n",
        )
        .unwrap();
        rt.click("settings-themes-refresh");
        rt.frame(0.0);
        assert!(rt.state.theme_error.is_none());
        assert_eq!(
            rt.state.tokens(false).window_bg,
            rune::color::hex("#abcdef").unwrap()
        );
    }

    #[test]
    fn config_error_shows_inline_with_line_number() {
        let dir = TempDir::new("inline-error");
        let path = dir.config_path();
        std::fs::write(&path, "[layout]\nsidebar_width = 10\n").unwrap();
        let mut state = State::new(Box::new(FakeEngine), ConfigStore::new(path));
        state.open_settings_page();
        let mut rt = runtime(state);
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("settings-error")
                && node.label().is_some_and(|label| label.contains("line 2"))
        }));
        // Saving while the file is invalid fails inline and does not destroy it.
        rt.click("settings-density-compact");
        rt.frame(0.0);
        assert_eq!(
            std::fs::read_to_string(dir.config_path()).unwrap(),
            "[layout]\nsidebar_width = 10\n"
        );
        let error = rt.state.settings.error.clone().expect("save error");
        assert!(error.contains("line 2"), "{error}");
    }

    #[test]
    fn wavestorm_keeps_themes_folder_path_case_verbatim() {
        let dir = TempDir::new("wavestorm-path-case");
        let path = dir.config_path();
        std::fs::write(&path, "[appearance]\ntheme = \"wavestorm\"\n").unwrap();
        let mut state = State::new(Box::new(FakeEngine), ConfigStore::new(path));
        state.open_settings_page();
        let tokens = state.tokens(false);
        assert!(tokens.uppercase_mono, "wavestorm uses uppercase labels");
        let expected_path = state.config_store.themes_dir().display().to_string();
        assert!(
            expected_path.chars().any(|c| c.is_ascii_lowercase()),
            "temp themes path must contain lowercase chars: {expected_path}"
        );
        let mut rt = runtime(state);
        rt.frame(0.0);
        let tree = rt.accessibility_tree();
        let dir_label = tree
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.author_id() == Some("settings-themes-dir"))
                    .then(|| node.label().map(str::to_string))
                    .flatten()
            })
            .expect("settings-themes-dir text node");
        assert!(
            dir_label.contains(&expected_path),
            "settings-themes-dir must keep exact filesystem path case under Wavestorm, got: {dir_label}"
        );
    }
}
