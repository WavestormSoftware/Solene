//! One setting as a row, with the control that fits it.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row};
use solene_core::Value;
use solene_core::settings::{Kind, Setting, setting};

use crate::icons;
use crate::state::{SEARCH_ENGINES, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, IconButton, REGULAR, Slide, Tone, size, sp};

/// Settings with free text. Saved with Enter or when the focus leaves.
const TEXTS: [&str; 2] = ["general.homepage", "pages.languages"];

#[derive(Default)]
struct Draft {
    edit: TextEdit,
    dirty: bool,
}

#[derive(Default)]
pub(super) struct Texts([Draft; TEXTS.len()]);

pub(super) fn poll(s: &mut State) {
    for (at, key) in TEXTS.iter().enumerate() {
        let focused = s.focused_key.as_deref() == Some(id(key).as_str());
        if focused {
            continue;
        }
        if s.parts.settings.texts.0[at].dirty {
            save(s, at);
        }
        let stored = s.config.text(key);
        let draft = &mut s.parts.settings.texts.0[at];
        if draft.edit.text != stored {
            draft.edit = TextEdit::new(stored);
        }
    }
}

fn save(s: &mut State, at: usize) {
    let draft = &mut s.parts.settings.texts.0[at];
    draft.dirty = false;
    let typed = draft.edit.text.trim().to_string();
    s.update_settings(|config| {
        config.set(TEXTS[at], Value::Text(typed));
    });
}

pub(super) fn id(key: &str) -> String {
    format!("set-{}", key.replace(['.', '_'], "-"))
}

pub(crate) fn set(s: &mut State, key: &'static str, value: Value, tx: &mut Tx) {
    s.update_settings(|config| {
        config.set(key, value);
    });
    tx.motion(s.motion().standard());
}

pub(super) fn titled(t: &ThemeTokens, title: &str, rows: Vec<El>) -> El {
    col()
        .key(format!("settings-group-{title}"))
        .w_full()
        .gap(sp(t, 12.0))
        .child(ui::section_title(t, title))
        .child(ui::group(t, rows))
}

/// Rows that depend on another choice stay away until they do something.
pub(super) fn applies(s: &State, key: &str) -> bool {
    let text = |key: &str| s.config.text(key);
    match key {
        "appearance.transparency_amount" => text("appearance.transparency") != "off",
        "appearance.site_colors_amount" => text("appearance.site_colors") == "subtle",
        "appearance.site_colors_keep" => text("appearance.site_colors") == "full",
        "appearance.site_colors_from" | "appearance.site_colors_accent" => {
            text("appearance.site_colors") != "off"
        }
        "start.image" => text("start.background") == "image",
        "tabs.sleep_after" | "tabs.sleep_pinned" => s.config.on("tabs.sleep"),
        "layout.sidebar_width" | "layout.collapsed" | "layout.sidebar_side" => {
            text("layout.tabs") == "vertical"
        }
        "start.daylight" => s.config.on("start.clock"),
        _ => true,
    }
}

/// Whether search can show the control itself.
pub(super) fn stands_alone(setting: &Setting) -> bool {
    let special = [
        "appearance.theme",
        "privacy.dns_server",
        "network.proxy_url",
        "network.proxy_user",
    ];
    !matches!(setting.kind, Kind::List(_)) && !special.contains(&setting.key)
}

pub(super) fn by_key(s: &State, t: &ThemeTokens, key: &str) -> El {
    setting(key).map_or_else(el, |setting| row_of(s, t, setting))
}

pub(super) fn row_of(s: &State, t: &ThemeTokens, setting: &'static Setting) -> El {
    let help = match setting.key {
        "appearance.transparency" if crate::state::is_x11() => {
            "Lets your wallpaper shine through the window, never through pages. X11 has no blur, so what lies behind stays sharp."
        }
        _ => setting.help,
    };
    let control = control(s, t, setting);
    let control = row()
        .gap(sp(t, 6.0))
        .center_y()
        .children(reset(s, t, setting))
        .child(row().key(format!("control-{}", setting.key)).child(control));
    ui::setting_row(t, setting.label, help, control).key(format!("row-{}", setting.key))
}

/// Back to the default, only there when it does something.
pub(super) fn reset(s: &State, t: &ThemeTokens, setting: &'static Setting) -> Option<El> {
    let key = setting.key;
    (!s.config.is_default(key)).then(|| {
        IconButton::new(
            format!("{}-reset", id(key)),
            format!("Reset {}", setting.label),
            &icons::ROTATE_CCW,
        )
        .small()
        .color(t.text_muted)
        .build(t, move |s, tx| set(s, key, setting.default(), tx))
    })
}

fn control(s: &State, t: &ThemeTokens, setting: &'static Setting) -> El {
    let (key, name) = (setting.key, setting.label);
    let id = id(key);
    match key {
        "search.default" => {
            let engines = SEARCH_ENGINES
                .iter()
                .map(|(id, name)| (id.to_string(), name.to_string()))
                .collect();
            let open = s.popover.as_deref() == Some(id.as_str());
            let now = s.config.text(key).to_lowercase();
            return ui::select(t, &id, name, engines, &now, open, move |s, value, tx| {
                set(s, key, Value::text(value), tx);
            });
        }
        "start.image" => {
            return file(t, &id, &s.config.text(key), "None", |s, tx| {
                crate::parts::start::choose_image(s, tx);
            });
        }
        "downloads.folder" => {
            let folder = crate::parts::tools::downloads_folder(s);
            let shown = folder.map(|path| short(&path)).unwrap_or_default();
            return file(t, &id, &shown, "None", choose_folder);
        }
        _ => {}
    }
    match setting.kind {
        Kind::Toggle(_) => ui::switch(t, id, name, s.config.on(key), move |s, on, tx| {
            set(s, key, Value::Bool(on), tx);
        }),
        Kind::Choice(_, options) => {
            let now = s.config.text(key);
            let letters: usize = options.iter().map(|(_, title)| title.chars().count()).sum();
            if options.len() <= 3 && letters <= 26 {
                return ui::segmented(t, &id, name, options, &now, move |s, value, tx| {
                    set(s, key, Value::text(value), tx);
                });
            }
            let names = options
                .iter()
                .map(|(value, title)| (value.to_string(), title.to_string()))
                .collect();
            let open = s.popover.as_deref() == Some(id.as_str());
            ui::select(t, &id, name, names, &now, open, move |s, value, tx| {
                set(s, key, Value::text(value), tx);
            })
        }
        Kind::Range {
            min,
            max,
            step,
            unit,
            ..
        } => {
            let slide = Slide {
                value: s.config.int(key),
                min,
                max,
                step,
                unit: match unit {
                    "%" => "%",
                    "px" => " px",
                    "min" => " min",
                    other => other,
                },
            };
            ui::slider(t, id, name, slide, move |s, value, _| {
                s.update_settings(|config| {
                    config.set(key, Value::Int(value));
                });
            })
        }
        Kind::Text(_, hint) => text(s, t, setting, hint),
        Kind::List(_) => ui::words(
            t,
            s.config.list(key).join(", "),
            size::BODY,
            REGULAR,
            t.text_secondary,
        ),
    }
}

fn text(s: &State, t: &ThemeTokens, setting: &'static Setting, hint: &str) -> El {
    let Some(at) = TEXTS.iter().position(|key| *key == setting.key) else {
        return el();
    };
    let field = Field::new(
        &id(setting.key),
        setting.label,
        &s.parts.settings.texts.0[at].edit,
    )
    .hint(hint)
    .build(
        t,
        move |s| &mut s.parts.settings.texts.0[at].edit,
        move |s, _| s.parts.settings.texts.0[at].dirty = true,
        move |s, event: &KeyEvent, _| {
            let enter = event.key == Key::Enter;
            if enter {
                save(s, at);
            }
            enter
        },
    );
    el().w(sp(t, 240.0)).child(field)
}

fn file(
    t: &ThemeTokens,
    id: &str,
    shown: &str,
    none: &str,
    choose: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let shown = shown
        .rsplit(std::path::MAIN_SEPARATOR)
        .next()
        .unwrap_or(shown);
    let shown = if shown.is_empty() { none } else { shown };
    row()
        .gap(sp(t, 12.0))
        .center_y()
        .child(
            ui::plain(t, shown, size::BODY, REGULAR, t.text_secondary)
                .max_w(200.0)
                .truncate(),
        )
        .child(ui::button(t, id, "Choose", Tone::Normal, choose))
}

fn short(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn choose_folder(s: &mut State, tx: &mut Tx) {
    let options = rune::FileDialogOptions {
        title: "Choose the downloads folder".into(),
        directory: crate::parts::tools::downloads_folder(s).filter(|path| path.is_dir()),
        ..Default::default()
    };
    tx.open_folder(
        options,
        crate::shell::answer(
            |s: &mut State, chosen: rune::FileDialogResult, tx: &mut Tx| match chosen {
                Ok(Some(path)) => {
                    if let Some(path) = path.to_str() {
                        set(s, "downloads.folder", Value::text(path), tx);
                    }
                }
                Ok(None) => {}
                Err(_) => s.notify(
                    crate::state::Notice::new("The file window could not be opened")
                        .icon(&icons::INFO),
                ),
            },
        ),
    );
}
