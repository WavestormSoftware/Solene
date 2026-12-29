//! The address field as you see it: the site while you read, the whole address
//! while you type.

use rune::{
    Align, AutoComplete, Color, Cx, El, HasPopup, Icon, PointerPress, Side, Span, el, row,
    text_input,
};
use solene_core::{AddressShows, LoadState, action_label};
use solene_services::omnibox::{UrlWarning, display_url};

use super::omnibox::{Panel, omnibox_panel};
use super::{SITE, menus};
use crate::icons;
use crate::shell::{Shell, edit, on, on_key, on1};
use crate::state::{State, internal_page_title, is_solene_scheme, run_action};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Menu, sp};

pub(super) const INPUT: &str = "address-input";
const FIELD: &str = "address-bar";
pub(super) const PANEL: &str = "suggestions";

/// The icon of one of Solene's own pages.
pub(super) fn own_page_icon(url: &str) -> &'static Icon {
    match internal_page_title(url) {
        Some("Settings") => &icons::SETTINGS,
        Some("History") => &icons::HISTORY,
        Some("Bookmarks") => &icons::BOOKMARK,
        Some("Downloads") => &icons::DOWNLOAD,
        Some("Passwords") => &icons::KEY_ROUND,
        Some("Extensions") => &icons::PUZZLE,
        Some("Diagnostics") => &icons::MONITOR,
        Some("Task manager") => &icons::ACTIVITY,
        _ => &icons::PANEL_TOP,
    }
}

pub(super) fn field(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, width: f32) -> El {
    let editing = s.address_focused;
    let (url, new_tab) = s
        .browser
        .active_tab()
        .map_or(("", true), |tab| (tab.url.as_str(), tab.is_new_tab()));
    let web = !new_tab && !is_solene_scheme(url);
    let warning = web.then(|| display_url(url).warning).flatten();

    // Buttons at both ends, so that the address knows how much room it has.
    let mut ends = 30.0 * 2.0;
    let mut lead = if web {
        site_button(s, t, cx, warning)
    } else {
        // The field has no site to tell about here.
        let icon = if new_tab || editing {
            &icons::SEARCH
        } else {
            own_page_icon(url)
        };
        el().size(ui::SMALL_CONTROL, ui::SMALL_CONTROL)
            .center()
            .child(ui::glyph(icon, 14.0, t.text_muted))
    };
    if warning == Some(UrlWarning::NotSecure) && !editing && width >= 260.0 {
        ends += 150.0;
        lead = row().center_y().child(lead).child(
            ui::words(t, "Not secure", ui::size::SMALL, ui::MEDIUM, t.danger)
                .key("not-secure")
                .role("status")
                .label("This page came over an open connection. Others can read and change it."),
        );
    }
    let mut trail = row().key("address-ends").gap(2.0).center_y();
    if let Some(percent) = s.active_zoom_percent()
        && width >= 180.0
    {
        ends += 96.0;
        trail = trail.child(zoom_chip(t, percent));
    }
    if s.can_bookmark() && !s.private_window && width >= 140.0 {
        trail = trail.child(star(s, t));
    }

    let shown = if editing {
        None
    } else {
        Some(resting(s, t, url, new_tab, (width - ends).max(40.0)))
    };
    let field = row()
        .key(FIELD)
        .role("group")
        .label("Address bar")
        .w(width)
        // Only between its two usual widths: it must not trail behind a window
        // that is being resized.
        .animated_width(
            width,
            if width >= super::plan::FIELD {
                rune::Anim::from(t.motion.gentle())
            } else {
                rune::Anim::INSTANT
            },
        )
        .h(ui::CONTROL)
        .px(3.0)
        .gap(2.0)
        .center_y()
        .on_background_press(on(|_: &mut State, tx: &mut rune::Tx| {
            tx.focus(INPUT, false)
        }));
    let field = ui::rounded(t, field, t.radius_address);
    let field = if editing {
        ui::ring(t, field.fill(t.raised)).box_shadow(ui::shadow(
            1.0,
            4.0,
            0.0,
            if t.dark { 0.3 } else { 0.08 },
        ))
    } else {
        field.fill(t.address_bg).hover(t.control_pressed)
    };
    let mut field = field
        .children(shown)
        .child(lead)
        .child(input(s, t, editing))
        .child(trail)
        .children(loading_line(s, t, width));
    if editing && s.suggestions_open && !s.parts.toolbar.rows.is_empty() {
        field = field.portal(ui::ROOT, suggestions(s, t, width));
    }
    if s.popover.as_deref() == Some(super::ADDRESS_MENU) {
        field = field.portal(ui::ROOT, menus::field_menu(s, t));
    }
    field
}

/// The address while nobody types: centred, with the site itself standing out.
fn resting(s: &State, t: &ThemeTokens, url: &str, new_tab: bool, room: f32) -> El {
    let one = |text: &str, weight, ink| {
        ui::words(t, text, ui::size::BODY, weight, ink)
            .max_w(room)
            .truncate()
    };
    let line = if new_tab {
        one(
            "Search or type an address",
            ui::REGULAR,
            t.address_placeholder,
        )
    } else if let Some(title) = internal_page_title(url) {
        one(title, ui::MEDIUM, t.address_text)
    } else {
        let shown = display_url(url);
        let full = s.config.toolbar.address_shows == AddressShows::Full;
        if shown.host.is_empty() {
            ui::plain(t, url, ui::size::BODY, ui::REGULAR, t.address_text)
                .max_w(room)
                .truncate()
        } else {
            // A long name loses its start: the end says whose site it is, and a
            // false one likes to hide that.
            let from = shown.prefix.len();
            let site = Span::new(from, from + shown.host.len())
                .weight(ui::MEDIUM)
                .color(t.address_text);
            let name = format!("{}{}", shown.prefix, shown.host);
            let name = ui::plain(t, name, ui::size::BODY, ui::REGULAR, t.text_muted)
                .spans(vec![site])
                .max_w(room)
                .truncate_head()
                .shrink_by(0.0);
            let rest = (full && shown.rest != "/").then(|| {
                ui::plain(
                    t,
                    shown.rest.clone(),
                    ui::size::BODY,
                    ui::REGULAR,
                    t.text_muted,
                )
                .truncate()
            });
            row().max_w(room).child(name).children(rest)
        }
    };
    row()
        .key("address-shown")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .child(line)
        .a11y_hidden()
}

fn input(s: &State, t: &ThemeTokens, editing: bool) -> El {
    let ui_state = &s.parts.toolbar;
    let open = editing && s.suggestions_open && !ui_state.rows.is_empty();
    // While you read, `resting` draws the address; the field below stays the
    // same element so that focus and screen readers keep their place.
    let ink = if editing {
        t.address_text
    } else {
        Color::TRANSPARENT
    };
    let hint = if editing {
        t.address_placeholder
    } else {
        Color::TRANSPARENT
    };
    let mut input = text_input(
        &s.address_edit,
        ui::font(t, ui::size::BODY, ui::REGULAR).lh(28.0),
    )
    .key(INPUT)
    .role("textbox")
    .label("Address and search")
    .single_line()
    .select_all_on_focus(true)
    .auto_complete(AutoComplete::Both)
    .expanded(open)
    .controls(PANEL)
    .grow(1.0)
    .min_w(0.0)
    .h(28.0)
    .px(4.0)
    .color(ink)
    .placeholder(ui::label(t, "Search or type an address"), hint)
    .on_edit(edit(|s: &mut State| &mut s.address_edit))
    .on_input_change(on(|s: &mut State, tx: &mut rune::Tx| {
        let was_open = s.suggestions_open;
        s.on_address_typed();
        // The list grows and goes, but its rows change at once while typing.
        if was_open != s.suggestions_open {
            tx.animated();
            tx.motion(s.motion().quick());
        }
    }))
    .on_pressing_change(on1(|s: &mut State, held: bool, tx: &mut rune::Tx| {
        s.parts.toolbar.held = held;
        tx.wake_after(std::time::Duration::from_millis(16));
    }))
    .on_input_key(on_key(|s: &mut State, event, tx| {
        s.on_address_key(event, tx)
    }))
    .on_secondary_press(on1(
        |s: &mut State, press: PointerPress, tx: &mut rune::Tx| {
            s.open_address_menu((press.x, press.y), tx)
        },
    ));
    if open {
        input = input.active_descendant(format!("{PANEL}-{}", s.selected_suggestion));
    }
    input
}

fn site_button(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, warning: Option<UrlWarning>) -> El {
    // An address says nothing about the connection. Until the engine tells us
    // more, only what is certainly wrong gets a mark.
    let (icon, note, color) = match warning {
        Some(UrlWarning::NotSecure) => (
            &icons::LOCK_OPEN,
            "The connection is not secure",
            Some(t.danger),
        ),
        Some(UrlWarning::Lookalike) => (
            &icons::SHIELD_ALERT,
            "This address may imitate another site",
            Some(t.danger),
        ),
        Some(UrlWarning::UserInfo) => (
            &icons::SHIELD_ALERT,
            "This address carries a user name",
            Some(t.danger),
        ),
        None => (&icons::SLIDERS_HORIZONTAL, "", None),
    };
    let open = s.popover.as_deref() == Some(SITE);
    let mut button = IconButton::new(SITE, action_label("menu.site"), icon)
        .small()
        .active(open);
    button.color = color;
    let mut button = button
        .build(t, |s, tx| {
            run_action(s, "menu.site", None, tx);
        })
        .description(note)
        .has_popup(HasPopup::Dialog)
        .expanded(open);
    if open {
        let panel =
            crate::parts::site::panel(s, t, cx).unwrap_or_else(|| plain_site_panel(s, t, note));
        button = button.portal(
            ui::ROOT,
            menus::hang(panel, SITE, Align::Start, |s, tx| s.close_popover(tx)),
        );
    }
    button
}

/// What the address alone can tell.
fn plain_site_panel(s: &State, t: &ThemeTokens, note: &str) -> El {
    let url = s.browser.active_tab().map_or("", |tab| tab.url.as_str());
    let shown = display_url(url);
    let mut about = rune::col()
        .w_full()
        .px(sp(t, 10.0))
        .pt(sp(t, 8.0))
        .pb(sp(t, 4.0))
        .gap(4.0)
        .child(
            ui::plain(
                t,
                format!("{}{}", shown.prefix, shown.host),
                ui::size::LARGE,
                ui::STRONG,
                t.text,
            )
            .truncate(),
        );
    if !note.is_empty() {
        about = about.child(ui::words(t, note, ui::size::SMALL, ui::MEDIUM, t.danger));
    }
    about = about.child(
        ui::plain(t, url, ui::size::SMALL, ui::REGULAR, t.text_muted)
            .wrap()
            .max_lines(3),
    );
    Menu::new(t, "site-panel")
        .width(300.0)
        .custom(about)
        .line()
        .item(
            ui::Item::action(s, "address.copy").icon(&icons::LINK),
            |s, tx| {
                s.close_popover(tx);
                run_action(s, "address.copy", None, tx);
            },
        )
        .build()
        .label(action_label("menu.site"))
}

fn zoom_chip(t: &ThemeTokens, percent: u32) -> El {
    let chip = row()
        .key("zoom-indicator")
        .role("button")
        .label(format!("Zoom {percent}%"))
        .description("Go back to 100%")
        .h(22.0)
        .px(6.0)
        .center()
        .on_press(on(|s: &mut State, tx: &mut rune::Tx| {
            run_action(s, "zoom.reset", None, tx);
        }))
        .child(
            ui::number(
                t,
                format!("{percent}%"),
                ui::size::SMALL,
                ui::MEDIUM,
                t.text_secondary,
            )
            .a11y_hidden(),
        );
    let chip = ui::pressable(
        t,
        ui::rounded(t, chip, t.radius_address - 5.0),
        t.control_hover,
        true,
    );
    ui::tooltip(t, chip, "Reset zoom".to_string(), None, Side::Bottom)
}

fn star(s: &State, t: &ThemeTokens) -> El {
    let marked = s.bookmarked_active();
    let name = if marked {
        "Remove bookmark"
    } else {
        "Bookmark this page"
    };
    let mut button = IconButton::new("bookmark-star", name, &icons::STAR)
        .small()
        .action(s, "bookmark.toggle");
    button.color = marked.then_some(t.accent);
    button
        .build(t, |s, tx| {
            run_action(s, "bookmark.toggle", None, tx);
            tx.motion(s.motion().quick());
        })
        .checked(marked)
}

/// The only place that shows loading. It waits a moment, so that a page that
/// is there at once shows nothing.
fn loading_line(s: &State, t: &ThemeTokens, width: f32) -> Option<El> {
    let LoadState::Loading { progress } = s.browser.active_tab()?.navigation.load else {
        return None;
    };
    let done = progress.unwrap_or(0.0).clamp(0.08, 1.0);
    let inset = if t.square { 0.0 } else { t.radius_address };
    let room = width - 2.0 * inset;
    let line = el()
        .key("loading-line")
        .w((room * done).round())
        .h(2.0)
        .radius(ui::radius(t, 1.0));
    let line = if t.gradient_start == t.gradient_end {
        line.fill(t.accent)
    } else {
        line.linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [(0.0, t.gradient_start), (1.0, t.gradient_end)],
        )
    };
    Some(
        el().key("loading")
            .role("progressbar")
            .label("Loading")
            .absolute(inset, ui::CONTROL - 2.0)
            .w(room)
            .h(2.0)
            .child(line)
            .enter_delay(0.2)
            .transition(rune::Transition::opacity())
            .transition_motion(t.motion.quick(), t.motion.gentle()),
    )
}

fn suggestions(s: &State, t: &ThemeTokens, width: f32) -> El {
    omnibox_panel(
        s,
        t,
        Panel {
            key: PANEL,
            width: width.max(320.0),
            typed: &s.parts.toolbar.typed,
            rows: &s.parts.toolbar.rows,
            selected: s.selected_suggestion,
        },
        |s, index, place, tx| s.pick_suggestion(index, place, tx),
        |s, index, tx| {
            s.selected_suggestion = index;
            s.forget_suggestion(tx);
        },
    )
    .anchored_fit(FIELD, Side::Bottom, Align::Center, 6.0)
}
