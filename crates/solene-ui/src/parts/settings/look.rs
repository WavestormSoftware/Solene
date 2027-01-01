//! Themes as small windows, painted with their real colors.

use rune::{El, Tx, col, el, row};
use solene_core::settings::setting;
use solene_core::{AppearanceMode, Value};

use super::rows::{self, id, set};
use crate::shell::on;
use crate::state::State;
use crate::theme::{ACCENTS, ThemeTokens, resolve_theme_detailed};
use crate::ui::{self, MEDIUM, REGULAR, Tone, size, sp};

/// A theme file from the themes folder, read once.
pub(super) struct Look {
    name: String,
    /// In light and in dark; the same for a theme that knows only one.
    tokens: Option<[ThemeTokens; 2]>,
}

const WIDE: f32 = 148.0;
const TALL: f32 = 92.0;

pub(super) fn refresh(s: &mut State) {
    let dir = s.config_store.themes_dir();
    let accent = s.config.appearance.accent.clone();
    let read = |name: &str, mode| resolve_theme_detailed(name, mode, false, &dir, &accent).ok();
    s.parts.settings.looks = s
        .settings
        .themes
        .iter()
        .map(|name| Look {
            name: name.clone(),
            tokens: read(name, AppearanceMode::Light)
                .zip(read(name, AppearanceMode::Dark))
                .map(|(light, dark)| [light, dark]),
        })
        .collect();
}

/// A theme file appeared or went away.
pub(super) fn poll(s: &mut State) -> bool {
    let looks = &s.parts.settings.looks;
    let same = looks.len() == s.settings.themes.len()
        && looks
            .iter()
            .zip(&s.settings.themes)
            .all(|(look, name)| look.name == *name);
    if !same {
        refresh(s);
    }
    !same
}

fn builtin(name: &str, dark: bool, accent: &str) -> ThemeTokens {
    let mode = if dark {
        AppearanceMode::Dark
    } else {
        AppearanceMode::Light
    };
    let nowhere = std::path::Path::new("");
    resolve_theme_detailed(name, mode, dark, nowhere, accent)
        .unwrap_or_else(|_| crate::theme::fallback_theme(mode, dark))
}

/// A window in small: sidebar with tabs, toolbar and page.
fn window(look: &ThemeTokens, w: f32, h: f32) -> El {
    let r = |value: f32| if look.square { 0.0 } else { value };
    let line =
        |x: f32, y: f32, w: f32, color| el().absolute(x, y).size(w, 4.0).radius(r(2.0)).fill(color);
    let side = 40.0;
    el().size(w, h)
        .fill(look.window_bg)
        .clip_rounded(0.0)
        .child(el().absolute(0.0, 0.0).size(w, 18.0).fill(look.toolbar_bg))
        .child(
            el().absolute(0.0, 18.0)
                .size(side, h - 18.0)
                .fill(look.sidebar_bg),
        )
        .child(
            el().absolute(6.0, 18.0)
                .size(side - 10.0, 10.0)
                .radius(r(3.0))
                .fill(look.tab_active_bg),
        )
        .child(line(10.0, 21.0, 16.0, look.tab_text))
        .child(line(10.0, 35.0, 20.0, look.tab_text_muted.alpha(0.6)))
        .child(line(10.0, 47.0, 13.0, look.tab_text_muted.alpha(0.6)))
        .child(
            el().absolute(w / 2.0 - 26.0, 5.0)
                .size(64.0, 8.0)
                .radius(r(3.0))
                .fill(look.address_bg),
        )
        .child(
            el().absolute(side, 18.0)
                .size(w - side - 5.0, h - 23.0)
                .radius(r(5.0))
                .fill(look.page_card_bg)
                .child(line(12.0, 12.0, 44.0, look.text))
                .child(line(12.0, 24.0, 66.0, look.text_muted.alpha(0.5)))
                .child(line(12.0, 34.0, 56.0, look.text_muted.alpha(0.5)))
                .child(
                    el().absolute(12.0, 46.0)
                        .size(26.0, 9.0)
                        .radius(r(3.0))
                        .fill(look.accent),
                ),
        )
}

fn card(
    t: &ThemeTokens,
    key: String,
    name: &str,
    plain: bool,
    chosen: bool,
    picture: El,
    pick: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let corner = t.radius_button;
    let picture = ui::rounded(t, picture.clip_rounded(0.0).a11y_hidden(), corner);
    let picture = ui::ring(t, picture);
    let edge = if chosen {
        t.accent
    } else {
        rune::Color::TRANSPARENT
    };
    let frame = ui::rounded(t, el().padding(3.0).border(2.0, edge), corner + 5.0).child(picture);
    let ink = if chosen { t.text } else { t.text_secondary };
    let words = if plain {
        ui::plain(t, name, size::BODY, MEDIUM, ink)
    } else {
        ui::words(t, name, size::BODY, MEDIUM, ink)
    };
    col()
        .key(key)
        .role("radio")
        .label(name.to_string())
        .checked(chosen)
        .focusable(true)
        .press_on_return()
        .radius(ui::radius(t, corner + 5.0))
        .cursor(rune::Cursor::Pointer)
        .gap(sp(t, 8.0))
        .items_center()
        .on_press(on(pick))
        .child(frame)
        .child(words.max_w(WIDE).truncate().a11y_hidden())
}

pub(super) fn cards(t: &ThemeTokens, name: &str, all: Vec<El>) -> El {
    row()
        .role("radiogroup")
        .label(name.to_string())
        .focus_group()
        .w_full()
        .flex_wrap()
        .gap(sp(t, 12.0))
        .children(all)
}

/// The themes from the themes folder.
pub(super) fn own(s: &State, t: &ThemeTokens) -> Vec<El> {
    let theme = s.config.appearance.theme.trim().to_lowercase();
    let mut all = vec![];
    for look in &s.parts.settings.looks {
        let picture = match &look.tokens {
            Some(tokens) => window(&tokens[usize::from(t.dark)], WIDE, TALL),
            None => el()
                .size(WIDE, TALL)
                .fill(t.address_bg)
                .center()
                .child(ui::words(
                    t,
                    "Has a mistake",
                    size::SMALL,
                    REGULAR,
                    t.danger,
                )),
        };
        let name = look.name.clone();
        all.push(card(
            t,
            format!("settings-theme-{name}"),
            &look.name,
            true,
            theme == look.name.to_lowercase(),
            picture,
            move |s, tx| pick(s, &name, tx),
        ));
    }
    all
}

pub(super) fn themes(s: &State, t: &ThemeTokens) -> El {
    let accent = s.config.appearance.accent.as_str();
    let custom = s.settings.custom_theme.is_some()
        && !crate::theme::is_builtin_theme(s.config.appearance.theme.trim());
    let mut all = vec![];
    for (name, title) in crate::state::BUILTIN_THEMES {
        let look = builtin(name, t.dark, accent);
        all.push(card(
            t,
            format!("settings-theme-{name}"),
            title,
            false,
            !custom,
            window(&look, WIDE, TALL),
            move |s, tx| pick(s, name, tx),
        ));
    }
    all.extend(own(s, t));
    let mut body = col()
        .w_full()
        .gap(sp(t, 28.0))
        .child(block(t, "Theme", cards(t, "Theme", all)));
    // Many themes are only light or only dark.
    if s.theme_pins_dark().is_none() {
        let mode = s.config.text("appearance.mode");
        let light = || window(&builtin("neutral", false, accent), WIDE, TALL);
        let dark = || window(&builtin("neutral", true, accent), WIDE, TALL);
        let both = el().size(WIDE, TALL).child(light()).child(
            el().absolute(WIDE / 2.0, 0.0)
                .size(WIDE / 2.0, TALL)
                .clip_rounded(0.0)
                .child(dark().absolute(-WIDE / 2.0, 0.0)),
        );
        let modes = [
            ("system", "Auto", both),
            ("light", "Light", light()),
            ("dark", "Dark", dark()),
        ];
        let modes = modes.into_iter().map(|(value, title, picture)| {
            card(
                t,
                format!("settings-mode-{value}"),
                title,
                false,
                mode == value,
                picture,
                move |s, tx| set(s, "appearance.mode", Value::text(value), tx),
            )
        });
        body = body.child(block(t, "Colors", cards(t, "Colors", modes.collect())));
    }
    let create = ui::button(
        t,
        "settings-theme-creator",
        "Open theme creator",
        Tone::Normal,
        |s, _| super::show(s, "themes"),
    );
    // A theme with an accent of its own leaves nothing to choose here.
    let fixed = s
        .theme_file()
        .is_some_and(|file| file.colors.contains_key("accent"));
    let mut list: Vec<El> = (!fixed).then(|| accents(s, t)).into_iter().collect();
    list.push(rows::by_key(s, t, "appearance.site_colors"));
    list.push(rows::by_key(s, t, "appearance.density"));
    list.push(ui::setting_row(
        t,
        "Your own themes",
        "Choose every color, corner and font.",
        create,
    ));
    body.child(ui::group(t, list))
}

pub(super) fn block(t: &ThemeTokens, title: &str, body: El) -> El {
    col()
        .key(format!("settings-group-{title}"))
        .w_full()
        .gap(sp(t, 12.0))
        .child(ui::section_title(t, title))
        .child(body)
}

pub(super) fn pick(s: &mut State, name: &str, tx: &mut Tx) {
    s.set_theme_choice(name);
    tx.motion(s.motion().standard());
}

fn accents(s: &State, t: &ThemeTokens) -> El {
    let now = s.config.appearance.accent.to_lowercase();
    let mut dots = row()
        .key(id("appearance.accent"))
        .role("radiogroup")
        .label("Accent")
        .focus_group()
        .gap(sp(t, 4.0));
    for (name, title) in ACCENTS {
        let mut look = t.clone();
        look.apply_accent(name);
        let on_it = now == *name;
        let dot = el()
            .size(18.0, 18.0)
            .radius(ui::radius(t, 9.0))
            .fill(look.accent);
        let edge = if on_it {
            look.accent
        } else {
            rune::Color::TRANSPARENT
        };
        let button = row()
            .key(format!("settings-accent-{name}"))
            .role("radio")
            .label(*title)
            .checked(on_it)
            .focusable(true)
            .press_on_return()
            .size(28.0, 28.0)
            .center()
            .radius(ui::radius(t, 14.0))
            .border(2.0, edge)
            .cursor(rune::Cursor::Pointer)
            .on_press(on(move |s: &mut State, tx: &mut Tx| {
                set(s, "appearance.accent", Value::text(*name), tx);
            }))
            .child(dot);
        dots = dots.child(ui::tooltip(
            t,
            button,
            (*title).to_string(),
            None,
            rune::Side::Top,
        ));
    }
    let about = setting("appearance.accent");
    let help = about.map_or("", |setting| setting.help);
    let back = about.and_then(|setting| rows::reset(s, t, setting));
    let control = row().gap(sp(t, 6.0)).center_y().children(back).child(dots);
    ui::setting_row(t, "Accent", help, control)
}
