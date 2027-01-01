//! The theme creator. It changes the theme file in use, so the whole window
//! is the preview.

use rune::{Color, El, Key, KeyEvent, TextEdit, Tx, col, el, row};
use solene_core::ThemeFileConfig;

use super::look;
use crate::icons;
use crate::shell::on;
use crate::state::{CustomThemeResult, Notice, State};
use crate::theme::{self, ThemeTokens};
use crate::ui::{self, Field, Hsv, IconButton, MEDIUM, REGULAR, Slide, Tone, size, sp};

const POPOVER: &str = "theme-color";
const UNDO_STEPS: usize = 200;
/// A theme is written this long after the last change, not for every step of
/// a drag.
const SAVE_AFTER: f64 = 0.25;
const LONGEST_NAME: usize = 60;

/// A colour somebody can choose.
struct Paint {
    field: &'static str,
    name: &'static str,
    note: &'static str,
    /// It lies over something else and can be see-through.
    glass: bool,
}

const fn paint(field: &'static str, name: &'static str, note: &'static str) -> Paint {
    Paint {
        field,
        name,
        note,
        glass: false,
    }
}

const fn glass(field: &'static str, name: &'static str, note: &'static str) -> Paint {
    Paint {
        glass: true,
        ..paint(field, name, note)
    }
}

const MAIN: &[Paint] = &[
    paint("window_bg", "Window", "Behind the toolbar and the tabs."),
    paint(
        "page_card_bg",
        "Pages",
        "Solene's own pages, menus and dialogs.",
    ),
    paint("text", "Text", "Quieter text follows it."),
    paint("accent", "Accent", "Focus, switches and what is chosen."),
];

#[rustfmt::skip]
const MORE: &[(&str, &[Paint])] = &[
    ("Toolbar and tabs", &[
        paint("toolbar_bg", "Toolbar", ""),
        paint("sidebar_bg", "Behind the tabs", ""),
        glass("tab_active_bg", "Open tab", ""),
        glass("tab_hover_bg", "Tab under the pointer", ""),
        paint("tab_text", "Open tab and address", "Their names."),
        paint("tab_text_muted", "Icons and other tabs", "And hints on the toolbar."),
    ]),
    ("Fields", &[
        glass("address_bg", "Address bar, fields and buttons", ""),
        glass("address_border", "Edge of the search field", "On the start page."),
        paint("address_text", "Address", "While you type it."),
        paint("address_placeholder", "Hints", ""),
    ]),
    ("Pages and menus", &[
        paint("raised", "Menus and dialogs", ""),
        paint("page_bg", "Reader view and panels", ""),
        paint("text_secondary", "Secondary text", ""),
        paint("text_muted", "Notes", ""),
        glass("divider", "Lines", ""),
        glass("grid_line", "Grid", "When the grid is on."),
        glass("scrim", "Behind a dialog", ""),
    ]),
    ("States", &[
        glass("control_hover", "Under the pointer", ""),
        glass("control_pressed", "Pressed and chosen", ""),
        paint("accent_text", "Text on the accent", ""),
        paint("accent_soft", "Soft accent", "Marks a row or a shortcut."),
        paint("danger", "Danger", ""),
    ]),
    ("Loading line", &[
        paint("gradient_start", "Start", ""),
        paint("gradient_end", "End", ""),
    ]),
];

/// Field, name and the largest corner.
const CORNERS: [(&str, &str, i64); 5] = [
    ("radius_window", "Window and dialogs", 32),
    ("radius_card", "Pages and menus", 32),
    ("radius_tab", "Tabs", 16),
    ("radius_address", "Address bar", 16),
    ("radius_button", "Buttons and fields", 16),
];

/// The colour that is being chosen.
struct Choice {
    field: &'static str,
    glass: bool,
    now: Hsv,
    /// 0 to 100.
    opacity: i64,
    hex: TextEdit,
}

impl Choice {
    fn new(field: &'static str, glass: bool, color: Color) -> Self {
        let rgb = rgb_of(color);
        let opacity = (color.a * 100.0).round() as i64;
        Self {
            field,
            // A file can make anything see-through; then it can be undone.
            glass: glass || opacity < 100,
            now: Hsv::from_rgb(rgb),
            opacity,
            hex: TextEdit::new(ui::hex(rgb)),
        }
    }

    fn written(&self) -> String {
        let rgb = ui::hex(self.now.rgb());
        if self.opacity >= 100 {
            return rgb;
        }
        let alpha = (self.opacity as f32 * 2.55).round() as u8;
        format!("{rgb}{alpha:02x}")
    }
}

#[derive(Default)]
struct Draft {
    edit: TextEdit,
    dirty: bool,
}

#[derive(Default)]
pub(super) struct Editor {
    /// The theme all of this belongs to.
    theme: String,
    /// Its name and its two fonts.
    texts: [Draft; 3],
    name_problem: Option<String>,
    past: Vec<ThemeFileConfig>,
    /// What the last step changed. More of the same is one step.
    step: Option<String>,
    choice: Option<Choice>,
    more: bool,
    save_at: Option<f64>,
    /// Fonts on this computer in lower case. Empty while nobody knows.
    fonts: Vec<String>,
}

const TEXTS: [&str; 3] = ["theme-name", "theme-font-sans", "theme-font-mono"];

pub(super) fn finds(query: &str) -> bool {
    "theme creator your own themes colours colors corners radius rounded fonts grid capitals custom"
        .contains(query)
}

pub(super) fn ask_fonts(s: &mut State) {
    if cfg!(test) || !s.parts.settings.creator.fonts.is_empty() {
        return;
    }
    s.background(
        || {
            let out = std::process::Command::new("fc-list")
                .args(["--format", "%{family}\n"])
                .output();
            let names = out.map(|out| String::from_utf8_lossy(&out.stdout).to_lowercase());
            let mut names: Vec<String> = names
                .unwrap_or_default()
                .split(['\n', ','])
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .collect();
            names.sort();
            names.dedup();
            names
        },
        |s, names| s.parts.settings.creator.fonts = names,
    );
}

/// The theme that can be changed now. Not one whose file has a mistake:
/// saving would throw away what its author is writing.
fn file(s: &State) -> Option<&ThemeFileConfig> {
    let file = s.theme_file()?;
    let cache = s.settings.custom_theme.as_ref()?;
    matches!(cache.result, CustomThemeResult::Ok(_)).then_some(file)
}

fn rgb_of(color: Color) -> u32 {
    let part =
        |value: f32| (rune::color::srgb_encode(value).clamp(0.0, 1.0) * 255.0).round() as u32;
    part(color.r) << 16 | part(color.g) << 8 | part(color.b)
}

// ---------------------------------------------------------------- changes

/// Change the theme. Steps with the same name become one for Undo.
fn change(s: &mut State, step: &str, to: impl FnOnce(&mut ThemeFileConfig)) {
    let Some(old) = file(s).cloned() else { return };
    let mut new = old.clone();
    to(&mut new);
    if new == old {
        return;
    }
    let editor = &mut s.parts.settings.creator;
    if editor.step.as_deref() != Some(step) {
        editor.past.push(old);
        if editor.past.len() > UNDO_STEPS {
            editor.past.remove(0);
        }
        editor.step = Some(step.to_string());
    }
    editor.save_at = None;
    s.change_theme(new);
}

fn undo(s: &mut State, tx: &mut Tx) {
    let editor = &mut s.parts.settings.creator;
    editor.step = None;
    editor.save_at = None;
    if let Some(old) = editor.past.pop() {
        s.change_theme(old);
        tx.motion(s.motion().standard());
    }
}

pub(super) fn set_color(s: &mut State, field: &'static str, color: String) {
    change(s, field, |file| {
        file.colors.insert(field.to_string(), color);
        if field == "page_card_bg" {
            match_ground(file);
        }
    });
}

/// A dark page needs the colours of a dark theme around it, and the other way
/// round.
fn match_ground(file: &mut ThemeFileConfig) {
    let page = file.colors.get("page_card_bg");
    let page = page.and_then(|color| rune::color::hex(color));
    if let (Some(page), Some(dark)) = (page, pinned(file))
        && !theme::suits(page, dark)
    {
        file.base = None;
        file.dark = Some(!dark);
    }
}

/// Light or dark, when the theme doesn't follow the system.
fn pinned(file: &ThemeFileConfig) -> Option<bool> {
    let dark_base = (file.base.as_deref() == Some("dark")).then_some(true);
    file.dark.or(dark_base)
}

/// Another colour in the open chooser, shown everywhere at once.
fn choose(s: &mut State, to: impl FnOnce(&mut Choice)) {
    let Some(choice) = &mut s.parts.settings.creator.choice else {
        return;
    };
    to(choice);
    let (field, color) = (choice.field, choice.written());
    set_color(s, field, color);
}

fn recolor(s: &mut State, to: &dyn Fn(Hsv) -> Hsv, _: &mut Tx) {
    choose(s, |choice| {
        choice.now = to(choice.now);
        choice.hex = TextEdit::new(ui::hex(choice.now.rgb()));
        // A colour nobody can see is no answer to choosing one.
        if choice.opacity == 0 {
            choice.opacity = 100;
        }
    });
}

/// Move faint text towards black or white until it can be read.
fn make_readable(s: &mut State, dark: bool, tx: &mut Tx) {
    let Some(mut next) = file(s).cloned() else {
        return;
    };
    readable(s, &mut next, dark);
    s.parts.settings.creator.step = None;
    change(s, "readable", |file| *file = next);
    s.parts.settings.creator.step = None;
    tx.motion(s.motion().standard());
}

fn readable(s: &State, next: &mut ThemeFileConfig, dark: bool) {
    let look = &s.config.appearance;
    match_ground(next);
    // Other text follows the main text, so look again after each one.
    for _ in 0..12 {
        let t = theme::resolve_custom_theme(&look.theme, next, look.mode, dark, &look.accent);
        let Some(first) = theme::faint(&t).into_iter().find(|one| {
            let color = ui::hex(rgb_of(one.better));
            next.colors.get(one.field) != Some(&color)
        }) else {
            return;
        };
        let color = ui::hex(rgb_of(first.better));
        next.colors.insert(first.field.to_string(), color);
    }
}

// ---------------------------------------------------------------- files

fn taken(s: &State, name: &str) -> bool {
    let name = name.to_lowercase();
    theme::is_builtin_theme(&name)
        || s.settings
            .themes
            .iter()
            .any(|one| one.to_lowercase() == name)
}

fn free_name(s: &State, wanted: &str) -> String {
    let numbered = (2..).map(|n| format!("{wanted} {n}"));
    std::iter::once(wanted.to_string())
        .chain(numbered)
        .find(|name| !taken(s, name))
        .unwrap_or_default()
}

fn path_of(s: &State, name: &str) -> std::path::PathBuf {
    s.config_store.themes_dir().join(format!("{name}.toml"))
}

/// Put a theme file in the folder and use it.
fn add(s: &mut State, name: &str, text: &str, tx: &mut Tx) -> bool {
    let path = path_of(s, name);
    if let Err(error) = solene_core::write_atomic(&path, text.as_bytes()) {
        s.settings.error = Some(format!("Could not save {}: {error}", path.display()));
        return false;
    }
    look::pick(s, name, tx);
    s.refresh_custom_themes();
    look::refresh(s);
    true
}

fn create(s: &mut State, dark: bool, tx: &mut Tx) {
    s.refresh_custom_themes();
    let name = free_name(s, "My theme");
    let start = ThemeFileConfig {
        dark: Some(dark),
        ..Default::default()
    };
    add(s, &name, &solene_core::update_theme_text("", &start), tx);
}

fn duplicate(s: &mut State, tx: &mut Tx) {
    s.save_theme();
    s.refresh_custom_themes();
    let now = s.config.appearance.theme.trim().to_string();
    let Ok(text) = std::fs::read_to_string(path_of(s, &now)) else {
        return;
    };
    let name = free_name(s, &format!("{now} copy"));
    add(s, &name, &text, tx);
}

fn delete(s: &mut State, tx: &mut Tx) {
    s.save_theme();
    let name = s.config.appearance.theme.trim().to_string();
    let path = path_of(s, &name);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    if !s.set_theme_choice("neutral") {
        return;
    }
    if let Err(error) = std::fs::remove_file(&path) {
        s.settings.error = Some(format!("Could not delete {}: {error}", path.display()));
        return;
    }
    s.refresh_custom_themes();
    look::refresh(s);
    tx.motion(s.motion().standard());
    let notice = Notice::new(format!("Deleted the theme {name}")).icon(&icons::TRASH_2);
    s.notify(notice.action("Undo", move |s, tx| {
        s.refresh_custom_themes();
        let name = free_name(s, &name);
        add(s, &name, &text, tx);
    }));
}

/// Give the theme the name that was typed.
fn rename(s: &mut State) {
    let old = s.config.appearance.theme.trim().to_string();
    let new = s.parts.settings.creator.texts[0]
        .edit
        .text
        .trim()
        .to_string();
    s.parts.settings.creator.name_problem = None;
    if new == old {
        return;
    }
    s.refresh_custom_themes();
    let same = new.to_lowercase() == old.to_lowercase();
    let problem = if new.is_empty() {
        Some("A theme needs a name.")
    } else if new.chars().count() > LONGEST_NAME {
        Some("This name is too long.")
    } else if !theme::valid_custom_theme_name(&new) {
        Some("A name can't contain a slash.")
    } else if !same && (taken(s, &new) || path_of(s, &new).exists()) {
        Some("Another theme has this name.")
    } else {
        None
    };
    if let Some(problem) = problem {
        s.parts.settings.creator.name_problem = Some(problem.to_string());
        return;
    }
    s.save_theme();
    let (from, to) = (path_of(s, &old), path_of(s, &new));
    if let Err(error) = std::fs::rename(&from, &to) {
        s.parts.settings.creator.name_problem = Some(format!("It could not be renamed: {error}"));
        return;
    }
    if !s.set_theme_choice(&new) {
        // The settings still name the old one.
        let _ = std::fs::rename(&to, &from);
        return;
    }
    // It is the same theme, with the same past.
    s.parts.settings.creator.theme = new;
    s.refresh_custom_themes();
    look::refresh(s);
}

fn save_text(s: &mut State, at: usize) {
    let draft = &mut s.parts.settings.creator.texts[at];
    if !std::mem::take(&mut draft.dirty) {
        return;
    }
    let typed = draft.edit.text.trim().to_string();
    match at {
        0 => rename(s),
        _ => change(s, TEXTS[at], |file| {
            let font = (!typed.is_empty()).then_some(typed);
            *(if at == 1 {
                &mut file.font_sans
            } else {
                &mut file.font_mono
            }) = font;
        }),
    }
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) {
    let name = s.config.appearance.theme.trim().to_string();
    if s.parts.settings.creator.theme != name {
        let old = std::mem::take(&mut s.parts.settings.creator);
        s.parts.settings.creator = Editor {
            theme: name.clone(),
            more: old.more,
            fonts: old.fonts,
            ..Editor::default()
        };
    }
    for (at, key) in TEXTS.iter().enumerate() {
        if s.focused_key.as_deref() == Some(*key) {
            continue;
        }
        save_text(s, at);
        if at == 0 && s.parts.settings.creator.name_problem.is_some() {
            continue;
        }
        let stored = match at {
            0 => s.config.appearance.theme.trim().to_string(),
            1 => file(s)
                .and_then(|file| file.font_sans.clone())
                .unwrap_or_default(),
            _ => file(s)
                .and_then(|file| file.font_mono.clone())
                .unwrap_or_default(),
        };
        let draft = &mut s.parts.settings.creator.texts[at];
        if draft.edit.text != stored {
            draft.edit = TextEdit::new(stored);
        }
    }
    let open = s
        .popover
        .as_deref()
        .is_some_and(|key| key.starts_with(POPOVER));
    if !open && s.parts.settings.creator.choice.take().is_some() {
        s.parts.settings.creator.step = None;
    }
    if !s.settings.theme_unsaved {
        return;
    }
    let at = *s
        .parts
        .settings
        .creator
        .save_at
        .get_or_insert(t + SAVE_AFTER);
    if t >= at {
        s.parts.settings.creator.save_at = None;
        s.save_theme();
        look::refresh(s);
    } else {
        tx.wake_after(std::time::Duration::from_secs_f64(at - t));
    }
}

// ---------------------------------------------------------------- view

pub(super) fn view(s: &State, t: &ThemeTokens) -> El {
    let dark = t.dark;
    let new = ui::button(t, "theme-new", "New theme", Tone::Primary, move |s, tx| {
        create(s, dark, tx);
    });
    let folder = ui::button(
        t,
        "settings-themes-folder",
        "Open folder",
        Tone::Normal,
        |s, tx| {
            let dir = s.config_store.themes_dir();
            let ready = std::fs::create_dir_all(&dir).is_ok() && tx.open_path(&dir).is_ok();
            if !ready {
                s.notify(Notice::new("The folder didn't open"));
            }
        },
    );
    let files = ui::group(
        t,
        [ui::setting_row(
            t,
            "Theme files",
            "A theme is a small text file. Put one in this folder to use it, or give yours to somebody else.",
            folder,
        )],
    );
    let own = look::own(s, t);
    let mut body = col().w_full().gap(sp(t, 28.0));
    if own.is_empty() {
        let empty = ui::empty_state(
            t,
            &icons::PALETTE,
            "No themes of your own yet",
            "Make one and change it while you look at it.",
            Some(new),
        );
        return body.child(empty).child(files);
    }
    let top = col()
        .w_full()
        .gap(sp(t, 16.0))
        .child(look::cards(t, "Your themes", own))
        .child(row().child(new));
    body = body.child(look::block(t, "Your themes", top));
    if let Some(file) = file(s) {
        body = body.children(editor(s, t, file));
    } else if s.theme_error.is_none() {
        let hint = "Choose one of your themes to change it.";
        body = body.child(ui::words(t, hint, size::BODY, REGULAR, t.text_secondary));
    }
    body.child(files)
}

fn editor(s: &State, t: &ThemeTokens, file: &ThemeFileConfig) -> Vec<El> {
    // As written: the window makes labels stronger when it is see-through.
    let look = s.theme_tokens(t.dark);
    let paints = |list: &'static [Paint]| -> Vec<El> {
        list.iter()
            .map(|paint| color_row(s, t, &look, file, paint))
            .collect()
    };
    let mut main = vec![ground(t, file)];
    main.extend(paints(MAIN));
    let mut all = vec![super::rows::titled(t, "This theme", vec![name_row(s, t)])];
    all.extend(warning(s, t, &look, file));
    all.push(super::rows::titled(t, "Colours", main));
    let more = s.parts.settings.creator.more;
    let title = if more {
        "Fewer colours"
    } else {
        "More colours"
    };
    all.push(
        row().child(
            ui::button(t, "theme-more", title, Tone::Normal, |s, tx| {
                let editor = &mut s.parts.settings.creator;
                editor.more = !editor.more;
                tx.motion(s.motion().standard());
            })
            .expanded(more),
        ),
    );
    if more {
        for (title, list) in MORE {
            all.push(super::rows::titled(t, title, paints(list)));
        }
    }
    all.push(super::rows::titled(t, "Corners", corners(t, &look, file)));
    all.push(super::rows::titled(
        t,
        "Space and window",
        space(s, t, &look, file),
    ));
    all.push(super::rows::titled(t, "Text", fonts(s, t, file)));
    all
}

fn name_row(s: &State, t: &ThemeTokens) -> El {
    let problem = s.parts.settings.creator.name_problem.as_deref();
    let name = el()
        .w(sp(t, 200.0))
        .child(text(s, t, 0, "Name", "My theme", problem));
    let tools = row()
        .gap(2.0)
        .child(
            IconButton::new("theme-undo", "Undo", &icons::UNDO_2)
                .enabled(!s.parts.settings.creator.past.is_empty())
                .build(t, undo),
        )
        .child(IconButton::new("theme-duplicate", "Duplicate", &icons::COPY).build(t, duplicate))
        .child(IconButton::new("theme-delete", "Delete", &icons::TRASH_2).build(t, delete));
    let control = row().gap(sp(t, 8.0)).center_y().child(name).child(tools);
    ui::setting_row(t, "Name", "", control)
}

fn text(
    s: &State,
    t: &ThemeTokens,
    at: usize,
    name: &str,
    hint: &str,
    problem: Option<&str>,
) -> El {
    Field::new(TEXTS[at], name, &s.parts.settings.creator.texts[at].edit)
        .hint(hint)
        .error(problem)
        .build(
            t,
            move |s| &mut s.parts.settings.creator.texts[at].edit,
            move |s, _| {
                s.parts.settings.creator.texts[at].dirty = true;
                if at == 0 {
                    s.parts.settings.creator.name_problem = None;
                }
            },
            move |s, event: &KeyEvent, _| {
                let enter = event.key == Key::Enter;
                if enter {
                    save_text(s, at);
                }
                enter
            },
        )
}

/// What can't be read, and a way out.
fn warning(s: &State, t: &ThemeTokens, look: &ThemeTokens, file: &ThemeFileConfig) -> Option<El> {
    let faint = theme::faint(look);
    if faint.is_empty() {
        return None;
    }
    let names: Vec<&str> = faint.iter().map(|one| one.name).collect();
    let note = format!("Too little contrast: {}.", names.join(", "));
    let mut fixed = file.clone();
    readable(s, &mut fixed, look.dark);
    let dark = look.dark;
    let fix = (fixed != *file).then(|| {
        ui::button(
            t,
            "theme-readable",
            "Make readable",
            Tone::Normal,
            move |s, tx| make_readable(s, dark, tx),
        )
    });
    let copy = col()
        .gap(3.0)
        .grow(1.0)
        .min_w(0.0)
        .child(ui::words(
            t,
            "Some things are hard to see",
            size::BODY,
            MEDIUM,
            t.text,
        ))
        .child(ui::words(t, note, size::SMALL, REGULAR, t.text_secondary).wrap());
    let box_ = row()
        .key("theme-warning")
        .role("status")
        .label("Some things are hard to see")
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 12.0))
        .gap(sp(t, 12.0))
        .center_y()
        .fill(t.danger.alpha(0.12))
        .child(ui::glyph(&icons::CONTRAST, ui::ICON, t.danger))
        .child(copy)
        .children(fix);
    Some(ui::rounded(t, box_, t.radius_card + 4.0))
}

fn ground(t: &ThemeTokens, file: &ThemeFileConfig) -> El {
    let now = match file
        .dark
        .or((file.base.as_deref() == Some("dark")).then_some(true))
    {
        None => "auto",
        Some(false) => "light",
        Some(true) => "dark",
    };
    let options = &[("auto", "Auto"), ("light", "Light"), ("dark", "Dark")];
    let control = ui::segmented(
        t,
        "theme-ground",
        "Starts from",
        options,
        now,
        |s, to, _| {
            change(s, "ground", |file| {
                file.base = None;
                file.dark = match to {
                    "light" => Some(false),
                    "dark" => Some(true),
                    _ => None,
                };
            });
        },
    );
    let note = "Fills in the colours you don't choose. Auto follows your system.";
    ui::setting_row(t, "Starts from", note, control)
}

/// Back to what the theme starts from, only there when it does something.
fn reset(
    t: &ThemeTokens,
    key: &str,
    name: &str,
    set: bool,
    back: impl Fn(&mut ThemeFileConfig) + 'static,
) -> Option<El> {
    let id = format!("{key}-reset");
    set.then(|| {
        IconButton::new(id.clone(), format!("Reset {name}"), &icons::ROTATE_CCW)
            .small()
            .color(t.text_muted)
            .build(t, move |s, tx| {
                change(s, &id, |file| back(file));
                tx.motion(s.motion().standard());
            })
    })
}

fn control(t: &ThemeTokens, back: Option<El>, control: El) -> El {
    row()
        .gap(sp(t, 6.0))
        .center_y()
        .children(back)
        .child(control)
}

fn color_row(
    s: &State,
    t: &ThemeTokens,
    look: &ThemeTokens,
    file: &ThemeFileConfig,
    paint: &'static Paint,
) -> El {
    let field = paint.field;
    let now = look
        .clone()
        .color_mut(field)
        .map_or(Color::TRANSPARENT, |color| *color);
    let key = format!("{POPOVER}-{}", field.replace('_', "-"));
    let open = s.popover.as_deref() == Some(key.as_str());
    let opacity = (now.a * 100.0).round();
    let value = match opacity as i64 {
        100 => ui::hex(rgb_of(now)),
        0 => "None".to_string(),
        some => format!("{} {some}%", ui::hex(rgb_of(now))),
    };
    let chip = el().size(44.0, 20.0).fill(now).a11y_hidden();
    let chip = ui::rounded(t, chip, 6.0).border(1.0, t.text.alpha(0.22));
    let toggle = key.clone();
    let trigger = row()
        .key(key.clone())
        .role("button")
        .label(paint.name)
        .a11y_value(value.clone())
        .expanded(open)
        .h(ui::CONTROL)
        .pl(sp(t, 12.0))
        .pr(6.0)
        .gap(sp(t, 10.0))
        .center_y()
        .on_press(on(move |s: &mut State, tx: &mut Tx| {
            s.parts.settings.creator.step = None;
            s.parts.settings.creator.choice = (!open).then(|| Choice::new(field, paint.glass, now));
            s.toggle_popover(&toggle, tx);
        }));
    let mut trigger = ui::pressable(
        t,
        ui::rounded(t, trigger, t.radius_button),
        t.address_bg,
        true,
    )
    .hover(t.control_pressed)
    .child(
        ui::number(t, value, size::SMALL, REGULAR, t.text_secondary)
            .min_w(52.0)
            .a11y_hidden(),
    )
    .child(chip);
    let choice = s.parts.settings.creator.choice.as_ref();
    if open && let Some(choice) = choice.filter(|choice| choice.field == field) {
        trigger = trigger.portal(
            ui::ROOT,
            ui::popover(t, "theme-picker", chooser(t, choice, paint.name))
                .anchored_fit(key.clone(), rune::Side::Bottom, rune::Align::End, 4.0)
                .modal_tx(true, on(|s: &mut State, tx: &mut Tx| s.close_popover(tx))),
        );
    }
    let set = file.colors.contains_key(field);
    let back = reset(t, &key, paint.name, set, move |file| {
        file.colors.remove(field);
    });
    ui::setting_row(t, paint.name, paint.note, control(t, back, trigger))
}

fn chooser(t: &ThemeTokens, choice: &Choice, name: &str) -> El {
    let wide = ui::SPECTRUM;
    let keys = ["theme-picker-square", "theme-picker-hue"];
    let spectrum = ui::spectrum(t, keys, choice.now, recolor, |s, tx| s.close_popover(tx));
    let wrong = ui::parse_hex(&choice.hex.text).is_none();
    let field = Field::new("theme-picker-hex", "Hex colour", &choice.hex)
        .hint("#rrggbb")
        .error(wrong.then_some("Six letters or digits, such as #ff8a5c"))
        .build(
            t,
            slot,
            |s, _| typed(s),
            |s, event, tx| {
                let enter = event.key == Key::Enter;
                if enter {
                    s.close_popover(tx);
                }
                enter
            },
        );
    let mut body = col()
        .role("dialog")
        .label(name.to_string())
        .padding(sp(t, 12.0))
        .gap(sp(t, 12.0))
        .children(spectrum)
        .child(el().w(wide).child(field));
    if choice.glass {
        let slide = Slide {
            value: choice.opacity,
            min: 0,
            max: 100,
            step: 1,
            unit: "%",
        };
        body = body
            .child(ui::words(t, "Opacity", size::SMALL, MEDIUM, t.text_secondary).a11y_hidden())
            .child(ui::slider(
                t,
                "theme-picker-opacity",
                "Opacity",
                slide,
                |s, value, _| choose(s, |choice| choice.opacity = value),
            ));
    }
    body
}

fn slot(s: &mut State) -> &mut TextEdit {
    let editor = &mut s.parts.settings.creator;
    match &mut editor.choice {
        Some(choice) => &mut choice.hex,
        // An edit can arrive after the chooser closed. The next poll puts the
        // stored font back.
        None => &mut editor.texts[2].edit,
    }
}

fn typed(s: &mut State) {
    let choice = s.parts.settings.creator.choice.as_ref();
    let Some(rgb) = choice.and_then(|choice| ui::parse_hex(&choice.hex.text)) else {
        return;
    };
    choose(s, |choice| {
        choice.now = Hsv::from_rgb(rgb);
        if choice.opacity == 0 {
            choice.opacity = 100;
        }
    });
}

fn corners(t: &ThemeTokens, look: &ThemeTokens, file: &ThemeFileConfig) -> Vec<El> {
    let square = ui::switch(
        t,
        "theme-square",
        "Square corners",
        look.square,
        |s, on, _| {
            change(s, "square", |file| file.square = Some(on));
        },
    );
    let mut all = vec![ui::setting_row(
        t,
        "Square corners",
        "No round corners anywhere.",
        square,
    )];
    if look.square {
        return all;
    }
    let now = [
        look.radius_window,
        look.radius_card,
        look.radius_tab,
        look.radius_address,
        look.radius_button,
    ];
    for ((field, name, max), value) in CORNERS.into_iter().zip(now) {
        let key = format!("theme-{}", field.replace('_', "-"));
        let slide = Slide {
            value: value.round() as i64,
            min: 0,
            max: max.max(value.round() as i64),
            step: 1,
            unit: " px",
        };
        let slider = ui::slider(t, key.clone(), name, slide, move |s, value, _| {
            change(s, field, |file| {
                file.radii.insert(field.to_string(), value as f32);
            });
        });
        let back = reset(t, &key, name, file.radii.contains_key(field), move |file| {
            file.radii.remove(field);
        });
        all.push(ui::setting_row(t, name, "", control(t, back, slider)));
    }
    all
}

fn space(s: &State, t: &ThemeTokens, look: &ThemeTokens, file: &ThemeFileConfig) -> Vec<El> {
    let percent = |value: f32, min, max, step| Slide {
        value: value.round() as i64,
        min,
        max,
        step,
        unit: "%",
    };
    let spacing = percent(look.spacing * 100.0, 80, 140, 5);
    let spacing = ui::slider(t, "theme-spacing", "Spacing", spacing, |s, value, _| {
        change(s, "spacing", |file| {
            file.spacing = Some(value as f32 / 100.0)
        });
    });
    let back = reset(
        t,
        "theme-spacing",
        "Spacing",
        file.spacing.is_some(),
        |file| {
            file.spacing = None;
        },
    );
    let spacing = ui::setting_row(
        t,
        "Spacing",
        "The room between and inside things.",
        control(t, back, spacing),
    );
    let amount = theme::shell_amount(s.wanted_alpha(look));
    let glass = percent(amount, 0, 100, 5);
    let glass = ui::slider(
        t,
        "theme-transparency",
        "Transparency",
        glass,
        |s, value, _| {
            change(s, "transparency", |file| {
                file.transparency = Some(value as f32)
            });
        },
    );
    let set = file.transparency.is_some();
    let back = reset(t, "theme-transparency", "Transparency", set, |file| {
        file.transparency = None;
    });
    let glass = ui::setting_row(
        t,
        "Transparency",
        "Goes before the one in Appearance.",
        control(t, back, glass),
    );
    let grid = ui::switch(t, "theme-grid", "Grid", look.grid_lines, |s, on, _| {
        change(s, "grid", |file| file.grid_lines = Some(on));
    });
    let grid = ui::setting_row(t, "Grid", "Thin lines behind Solene's own pages.", grid);
    vec![spacing, glass, grid]
}

fn fonts(s: &State, t: &ThemeTokens, file: &ThemeFileConfig) -> Vec<El> {
    let editor = &s.parts.settings.creator;
    let font = |at: usize, name: &str, note: &str, hint: &str| {
        let typed = editor.texts[at].edit.text.trim().to_lowercase();
        let ours = ["", "inter", "ui-monospace"].contains(&typed.as_str());
        let known = ours || editor.fonts.is_empty() || editor.fonts.contains(&typed);
        // Not while somebody types it.
        let busy = s.focused_key.as_deref() == Some(TEXTS[at]);
        let problem = (!known && !busy).then_some("Not on this computer");
        let field = el()
            .w(sp(t, 200.0))
            .child(text(s, t, at, name, hint, problem));
        ui::setting_row(t, name, note, field)
    };
    let capitals = file.uppercase_mono.unwrap_or(false);
    let capitals = ui::switch(
        t,
        "theme-capitals",
        "Labels in capitals",
        capitals,
        |s, on, _| {
            change(s, "capitals", |file| file.uppercase_mono = Some(on));
        },
    );
    vec![
        font(1, "Font", "The name of a font on this computer.", "Inter"),
        font(2, "Fixed-width font", "", "System"),
        ui::setting_row(
            t,
            "Labels in capitals",
            "Solene's own words, in the fixed-width font.",
            capitals,
        ),
    ]
}
