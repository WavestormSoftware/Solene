//! Settings: the page, the shortcut editor and the shortcut overview.
//!
//! Most rows come straight from the list in `solene_core::settings`.

mod about;
mod creator;
mod keys;
mod look;
mod rows;
#[cfg(test)]
mod tests;
mod toolbar;

use rune::{Cx, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row};
use solene_core::settings::{SETTINGS, Section, Setting};
use solene_engine::EngineEvent;

use crate::icons;
use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, MEDIUM, REGULAR, STRONG, Tone, size, sp};

pub(crate) use rows::set;

const PAGE: &str = "solene://settings";
const NAV: f32 = 184.0;
/// Below this the sections move into a list above the rows.
const NARROW: f32 = 660.0;

#[derive(Default)]
pub(crate) struct Ui {
    find: TextEdit,
    texts: rows::Texts,
    looks: Vec<look::Look>,
    creator: creator::Editor,
    bar: toolbar::Editor,
    keys: keys::Editor,
    pub(crate) overview: bool,
    /// Whether links from other apps come here. `None` while nobody knows.
    default_browser: Option<bool>,
    open: bool,
}

pub(crate) use about::set_commit;

pub(crate) const SCENES: &[SceneEntry] = &[
    ("settings", |s| scene(s, "general")),
    ("settings-appearance", |s| scene(s, "appearance")),
    ("settings-themes", |s| scene(s, "themes")),
    ("settings-start", |s| scene(s, "start")),
    ("settings-toolbar", |s| scene(s, "toolbar")),
    ("settings-tabs", |s| scene(s, "tabs")),
    ("settings-privacy", |s| scene(s, "privacy")),
    ("settings-network", |s| scene(s, "network")),
    ("settings-shortcuts", |s| scene(s, "shortcuts")),
    ("settings-recording", |s| {
        scene(s, "shortcuts");
        keys::scene(s);
    }),
    ("settings-about", |s| scene(s, "about")),
    ("settings-search", |s| {
        scene(s, "general");
        s.parts.settings.find = TextEdit::new("dark".to_string());
    }),
    ("shortcuts", |s| s.parts.settings.overview = true),
];

fn scene(s: &mut State, section: &str) {
    crate::state::reset_browser(s);
    let tab = s.browser.new_tab(format!("{PAGE}/{section}"), "Settings");
    s.browser.active_tab = Some(tab);
    s.browser.finish_load(tab, None, None);
    s.address_focused = false;
    opened(s);
}

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    match action {
        "settings.open" => {
            s.close_popover(tx);
            s.navigate_active(PAGE);
        }
        "shortcuts.open" => {
            s.close_popover(tx);
            s.parts.settings.overview = !s.parts.settings.overview;
            tx.motion(s.motion().standard());
        }
        _ => return false,
    }
    true
}

pub(crate) fn event(_s: &mut State, _event: &EngineEvent) -> bool {
    false
}

fn section_at(path: &str) -> Option<Section> {
    let mut parts = path.split(['?', '#']).next()?.split('/');
    if parts.next()? != "settings" {
        return None;
    }
    Some(
        parts
            .next()
            .and_then(Section::from_id)
            .unwrap_or(Section::General),
    )
}

/// The section in front, if Settings is.
fn current(s: &State) -> Option<Section> {
    let url = &s.browser.active_tab()?.url;
    section_at(url.strip_prefix("solene://")?)
}

fn opened(s: &mut State) {
    s.refresh_custom_themes();
    look::refresh(s);
    about::ask_default(s);
    creator::ask_fonts(s);
}

pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let open = current(s).is_some();
    let was = std::mem::replace(&mut s.parts.settings.open, open);
    if !open {
        s.save_theme();
        s.parts.settings.keys.stop();
        return false;
    }
    if !was {
        opened(s);
    }
    rows::poll(s);
    creator::poll(s, t, tx);
    keys::poll(s, tx);
    !was || look::poll(s)
}

pub(crate) fn overlays(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    s.parts
        .settings
        .overview
        .then(|| keys::overview(s, t))
        .into_iter()
        .collect()
}

pub(crate) fn page(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, path: &str) -> Option<El> {
    let section = section_at(path)?;
    let query = s.parts.settings.find.text.trim().to_lowercase();
    let width = s
        .browser
        .active_tab_id()
        .and_then(|tab| s.tab_rect(tab))
        .map_or(1000.0, |rect| rect[2]);
    let narrow = width < NARROW;
    let find = ui::search_field(
        t,
        Field::new("settings-find", "Search settings", &s.parts.settings.find)
            .hint("Search settings"),
        |s| &mut s.parts.settings.find,
        |_, _| {},
        |s, event: &KeyEvent, _| {
            let clear = event.key == Key::Escape && !s.parts.settings.find.text.is_empty();
            if clear {
                s.parts.settings.find.clear();
            }
            clear
        },
    );
    let mut body = col()
        .w_full()
        .max_w(sp(t, 680.0))
        .px(sp(t, 24.0))
        .py(sp(t, 32.0))
        .gap(sp(t, 28.0));
    if narrow {
        let open = s.popover.as_deref() == Some("settings-sections");
        let names = Section::ALL
            .iter()
            .map(|one| (one.id().to_string(), one.label().to_string()))
            .collect();
        let choice = ui::select(
            t,
            "settings-sections",
            "Section",
            names,
            section.id(),
            open,
            |s, id, _| show(s, id),
        );
        let top = row()
            .w_full()
            .gap(sp(t, 8.0))
            .child(choice)
            .child(el().grow(1.0).min_w(0.0).child(find));
        body = body.child(top);
        body = with_content(s, t, cx, body, section, &query);
        return Some(frame(
            section,
            &query,
            col().w_full().items_center().child(body),
        ));
    }
    let nav = nav(t, section, query.is_empty(), find);
    let body = with_content(s, t, cx, body, section, &query);
    let right = frame(section, &query, col().w_full().items_center().child(body));
    Some(
        row()
            .key("settings-page")
            .w_full()
            .h_full()
            .child(nav)
            .child(el().grow(1.0).min_w(0.0).h_full().child(right)),
    )
}

/// Every section scrolls on its own, and starts at its top.
fn frame(section: Section, query: &str, body: El) -> El {
    let key = if query.is_empty() {
        format!("settings-scroll-{}", section.id())
    } else {
        "settings-scroll-found".to_string()
    };
    col()
        .key(key)
        .role("main")
        .label("Settings")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(body)
}

fn show(s: &mut State, section: &str) {
    s.parts.settings.find.clear();
    s.navigate_active(&format!("{PAGE}/{section}"));
}

/// Lead to one setting: it stands alone, as if somebody searched for it.
pub(crate) fn show_setting(s: &mut State, setting: &Setting) {
    s.open_settings_page();
    show(s, setting.section.id());
    s.parts.settings.find = TextEdit::new(setting.label.to_string());
}

fn nav(t: &ThemeTokens, now: Section, marked: bool, find: El) -> El {
    let mut list = col()
        .key("settings-nav")
        .role("tablist")
        .label("Sections")
        .w(sp(t, NAV) + 24.0)
        .h_full()
        .pl(sp(t, 16.0))
        .pr(sp(t, 8.0))
        .py(sp(t, 32.0))
        .gap(2.0)
        .scroll(ScrollSpec::default())
        .child(
            row()
                .pl(sp(t, 10.0))
                .pb(sp(t, 12.0))
                .child(ui::words(t, "Settings", size::TITLE, STRONG, t.text).role("heading")),
        )
        .child(row().w_full().pb(sp(t, 12.0)).child(find));
    for &section in Section::ALL {
        let on = marked && section == now;
        let id = section.id();
        let item = row()
            .key(format!("settings-nav-{id}"))
            .role("tab")
            .label(section.label())
            .a11y_selected(on)
            .w_full()
            .h(sp(t, 32.0))
            .px(sp(t, 10.0))
            .gap(sp(t, 10.0))
            .center_y()
            .on_press(crate::shell::on(move |s: &mut State, _: &mut Tx| {
                show(s, id)
            }));
        let item = ui::rounded(t, item, t.radius_button);
        let rest = if on {
            t.control_pressed
        } else {
            rune::Color::TRANSPARENT
        };
        let ink = if on { t.text } else { t.text_secondary };
        list = list.child(
            ui::pressable(t, item, rest, true)
                .child(ui::glyph(picture(section), ui::ICON, ink))
                .child(ui::words(t, section.label(), size::BODY, MEDIUM, ink).a11y_hidden()),
        );
    }
    list
}

fn picture(section: Section) -> &'static rune::Icon {
    match section {
        Section::General => &icons::SETTINGS,
        Section::Appearance => &icons::PALETTE,
        Section::Themes => &icons::PENCIL,
        Section::StartPage => &icons::SUNRISE,
        Section::Toolbar => &icons::PANEL_TOP,
        Section::Tabs => &icons::PANEL_LEFT,
        Section::Search => &icons::SEARCH,
        Section::Privacy => &icons::SHIELD,
        Section::Passwords => &icons::KEY_ROUND,
        Section::Downloads => &icons::DOWNLOAD,
        Section::Pages => &icons::FILE_TEXT,
        Section::Network => &icons::GLOBE,
        Section::Shortcuts => &icons::KEYBOARD,
        Section::About => &icons::INFO,
    }
}

fn with_content(
    s: &State,
    t: &ThemeTokens,
    cx: &mut Cx<Shell>,
    mut body: El,
    section: Section,
    query: &str,
) -> El {
    body = body.key("settings-body").children(problem(s, t));
    if !query.is_empty() {
        return found(s, t, body, query);
    }
    body = body.child(ui::words(t, section.label(), size::TITLE, STRONG, t.text).role("heading"));
    let skip: &[&str] = match section {
        Section::Appearance => {
            body = body.child(look::themes(s, t));
            &["Theme"]
        }
        Section::Toolbar => {
            body = body.child(toolbar::editor(s, t));
            &["Buttons"]
        }
        // These have rows of their own in the privacy part.
        Section::Privacy => {
            body = body.children(crate::parts::privacy::settings_section(s, t, cx));
            &["Ads and trackers", "Connections", "Browsing data"]
        }
        Section::Network => {
            return body.child(crate::parts::privacy::proxy_section(s, t));
        }
        Section::Themes => return body.child(creator::view(s, t)),
        Section::Shortcuts => return body.child(keys::list(s, t, "")),
        Section::About => return body.child(about::view(s, t, cx)),
        _ => &[],
    };
    if section == Section::General {
        body = body.child(about::default_browser(s, t));
    }
    let mut groups: Vec<(&str, Vec<&Setting>)> = Vec::new();
    for setting in SETTINGS.iter().filter(|one| one.section == section) {
        if skip.contains(&setting.group) || !rows::applies(s, setting.key) {
            continue;
        }
        match groups.iter_mut().find(|(name, _)| *name == setting.group) {
            Some((_, list)) => list.push(setting),
            None => groups.push((setting.group, vec![setting])),
        }
    }
    for (name, list) in groups {
        let rows = list.into_iter().map(|setting| rows::row_of(s, t, setting));
        body = body.child(rows::titled(t, name, rows.collect()));
    }
    if section == Section::Passwords {
        if let Some(extension) = s.passwords_extension() {
            let name = format!("{} looks after your passwords", extension.name);
            let note = "Solene doesn't offer to save or fill them in. You can change this in the extension's own settings.";
            body = body.child(ui::group(t, [ui::setting_row(t, &name, note, rune::el())]));
        }
        let open = ui::button(t, "settings-passwords", "Show", Tone::Normal, |s, _| {
            s.navigate_active("solene://passwords")
        });
        let row = ui::setting_row(t, "Your passwords", "See, change and import them.", open);
        body = body.child(ui::group(t, [row]));
    }
    if section == Section::Privacy {
        body = body.child(rows::titled(
            t,
            "Links",
            vec![rows::by_key(s, t, "privacy.clean_links")],
        ));
    }
    body
}

/// What is wrong with a file, in words with a line number.
fn problem(s: &State, t: &ThemeTokens) -> Option<El> {
    let config = s.settings.error.clone().or_else(|| {
        let error = s.config_error.as_ref()?;
        Some(format!("{}: {error}", s.config_store.path().display()))
    });
    let text = config.or_else(|| s.theme_error.clone())?;
    let box_ = row()
        .key("settings-error")
        .role("alert")
        .label(text.clone())
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 12.0))
        .gap(sp(t, 12.0))
        .center_y()
        .fill(t.danger.alpha(0.12))
        .child(ui::glyph(&icons::CIRCLE_ALERT, ui::ICON, t.danger))
        .child(
            ui::plain(t, text, size::BODY, REGULAR, t.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        );
    Some(ui::rounded(t, box_, t.radius_card))
}

fn found(s: &State, t: &ThemeTokens, mut body: El, query: &str) -> El {
    let mut any = false;
    for &section in Section::ALL {
        let mut here: Vec<El> = Vec::new();
        for setting in SETTINGS.iter().filter(|one| one.section == section) {
            if !setting.matches(query) {
                continue;
            }
            // Some only make sense next to others: they lead to their place.
            let whole = rows::stands_alone(setting) && rows::applies(s, setting.key);
            here.push(if whole {
                rows::row_of(s, t, setting)
            } else {
                let id = section.id();
                let key = format!("settings-go-{}", setting.key);
                let go = ui::button(t, key, "Show", Tone::Normal, move |s, _| show(s, id));
                ui::setting_row(t, setting.label, setting.help, go)
            });
        }
        if !here.is_empty() {
            any = true;
            body = body.child(rows::titled(t, section.label(), here));
        }
    }
    if creator::finds(query) {
        any = true;
        let go = ui::button(t, "settings-go-themes", "Show", Tone::Normal, |s, _| {
            show(s, Section::Themes.id());
        });
        let row = ui::setting_row(
            t,
            "Your own themes",
            "Choose every colour, corner and font.",
            go,
        );
        body = body.child(rows::titled(t, Section::Themes.label(), vec![row]));
    }
    if keys::finds(query) {
        any = true;
        body = body.child(keys::list(s, t, query));
    }
    if !any {
        body = body.child(ui::empty_state(
            t,
            &icons::SEARCH,
            "Nothing found",
            "Try another word, such as dark, tabs or proxy.",
            None,
        ));
    }
    body
}
