//! Shortcuts: the list where they are changed by pressing them, and the
//! overview on Ctrl+/.

use rune::{El, Key, KeyEvent, ScrollSpec, Tx, col, el, row};
use solene_core::actions::{ACTIONS, ActionSpec, action_label};
use solene_core::keys::{self, chord_label};

use crate::icons;
use crate::shell::on_key;
use crate::state::{State, chord_of};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, MEDIUM, REGULAR, STRONG, Tone, size, sp};

const RECORDER: &str = "shortcut-recorder";

#[derive(Default)]
pub(super) struct Editor {
    action: Option<&'static str>,
    /// The recorder had the keyboard; losing it ends the recording.
    seen: bool,
    problem: Option<Problem>,
}

enum Problem {
    Wrong(String),
    /// The chord already does this.
    Taken {
        chord: String,
        by: String,
    },
}

impl Editor {
    pub(super) fn stop(&mut self) {
        *self = Self::default();
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    let here = s
        .focused_key
        .as_deref()
        .is_some_and(|key| key == RECORDER || key.starts_with("shortcut-ask"));
    let editor = &mut s.parts.settings.keys;
    if editor.action.is_none() {
        return;
    }
    if here {
        editor.seen = true;
    } else if editor.seen && editor.problem.is_none() {
        editor.stop();
        tx.motion(s.motion().standard());
    }
}

fn begin(s: &mut State, action: &'static str, tx: &mut Tx) {
    s.parts.settings.keys = Editor {
        action: Some(action),
        ..Editor::default()
    };
    tx.focus(RECORDER, true);
    tx.motion(s.motion().standard());
}

fn end(s: &mut State, tx: &mut Tx) {
    if let Some(action) = s.parts.settings.keys.action {
        tx.focus(format!("shortcut-change-{action}"), true);
    }
    s.parts.settings.keys.stop();
    tx.motion(s.motion().standard());
}

/// While recording every key belongs to the recorder, also Ctrl+W.
fn record(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(action) = s.parts.settings.keys.action else {
        return false;
    };
    let plain = !event.mods.ctrl && !event.mods.alt && !event.mods.shift && !event.mods.cmd;
    match event.key {
        Key::Escape if plain => {
            end(s, tx);
            return true;
        }
        Key::Tab if !event.mods.ctrl => return false,
        Key::Backspace | Key::Delete if plain => {
            change(s, |config| {
                for chord in keys::chords_for(config, action) {
                    keys::unbind(config, &chord);
                }
            });
            end(s, tx);
            return true;
        }
        _ => {}
    }
    let Some(chord) = chord_of(event) else {
        return true;
    };
    let problem =
        match keys::parse_chord(&chord).and_then(|chord| keys::bindable(&chord).map(|()| chord)) {
            Err(message) => Some(Problem::Wrong(message)),
            Ok(chord) => match keys::action_for(&s.config, &chord) {
                Some(by) if by != action => Some(Problem::Taken { chord, by }),
                Some(_) => None,
                None => {
                    bind(s, &chord, action);
                    None
                }
            },
        };
    if problem.is_some() {
        s.parts.settings.keys.problem = problem;
        tx.motion(s.motion().standard());
    } else {
        end(s, tx);
    }
    true
}

fn change(s: &mut State, change: impl FnOnce(&mut solene_core::Config)) {
    s.update_settings(change);
}

/// The new chord takes the place of the old ones.
fn bind(s: &mut State, chord: &str, action: &str) {
    change(s, |config| {
        for old in keys::chords_for(config, action) {
            keys::unbind(config, &old);
        }
        keys::bind(config, chord, action);
    });
}

fn matches(spec: &ActionSpec, query: &str) -> bool {
    let hay = format!("{} {} {}", spec.label, spec.group, spec.words).to_lowercase();
    query.split_whitespace().all(|word| hay.contains(word))
}

fn shown() -> impl Iterator<Item = &'static ActionSpec> {
    ACTIONS
        .iter()
        .filter(|spec| spec.listed() && crate::parts::toolbar::is_ready(spec.id))
}

pub(super) fn finds(query: &str) -> bool {
    shown().any(|spec| matches(spec, query))
}

fn groups(query: &str) -> Vec<(&'static str, Vec<&'static ActionSpec>)> {
    let mut groups: Vec<(&str, Vec<&ActionSpec>)> = Vec::new();
    for spec in shown().filter(|spec| matches(spec, query)) {
        match groups.iter_mut().find(|(name, _)| *name == spec.group) {
            Some((_, list)) => list.push(spec),
            None => groups.push((spec.group, vec![spec])),
        }
    }
    groups
}

pub(super) fn list(s: &State, t: &ThemeTokens, query: &str) -> El {
    let mut body = col().w_full().gap(sp(t, 28.0));
    if query.is_empty() {
        let changed = shown().any(|spec| keys::is_changed(&s.config, spec.id));
        body = body.child(
            row()
                .w_full()
                .gap(sp(t, 24.0))
                .center_y()
                .child(
                    ui::words(
                        t,
                        "Choose an action and press the keys you want for it.",
                        size::BODY,
                        REGULAR,
                        t.text_secondary,
                    )
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0),
                )
                .child(ui::button_if(
                    t,
                    "shortcuts-reset",
                    "Reset all",
                    Tone::Quiet,
                    changed,
                    |s, tx| {
                        change(s, |config| config.keys.clear());
                        s.parts.settings.keys.stop();
                        tx.motion(s.motion().standard());
                    },
                )),
        );
    }
    for (name, list) in groups(query) {
        let name = if query.is_empty() {
            name.to_string()
        } else {
            format!("Shortcuts: {name}")
        };
        let rows = list.into_iter().map(|spec| line(s, t, spec)).collect();
        body = body.child(super::rows::titled(t, &name, rows));
    }
    body
}

fn line(s: &State, t: &ThemeTokens, spec: &'static ActionSpec) -> El {
    let id = spec.id;
    let editor = &s.parts.settings.keys;
    let recording = editor.action == Some(id);
    let chords = keys::chords_for(&s.config, id);
    let mut line = row()
        .w_full()
        .min_h(sp(t, 44.0))
        .px(sp(t, 16.0))
        .py(sp(t, 6.0))
        .gap(sp(t, 12.0))
        .center_y()
        .child(
            ui::words(t, spec.label, size::BODY, MEDIUM, t.text)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        );
    if recording {
        let field = row()
            .key(RECORDER)
            .role("textbox")
            .label(format!("New shortcut for {}", spec.label))
            .description("Press the keys. Escape cancels, Backspace removes the shortcut.")
            .focusable(true)
            .h(sp(t, 30.0))
            .px(sp(t, 12.0))
            .center()
            .fill(t.accent_soft)
            .on_key(on_key(record))
            .child(ui::words(t, "Press the keys", size::BODY, MEDIUM, t.text).a11y_hidden());
        line = line.child(ui::rounded(t, field, t.radius_button));
    } else {
        if keys::is_changed(&s.config, id) {
            line = line.child(
                IconButton::new(
                    format!("shortcut-reset-{id}"),
                    format!("Reset {}", spec.label),
                    &icons::ROTATE_CCW,
                )
                .small()
                .color(t.text_muted)
                .build(t, move |s, tx| {
                    change(s, |config| keys::reset_action(config, id));
                    tx.motion(s.motion().standard());
                }),
            );
        }
        let labels: Vec<String> = chords.iter().map(|chord| chord_label(chord)).collect();
        let spoken = if labels.is_empty() {
            "none".to_string()
        } else {
            labels.join(" or ")
        };
        let mut button = row()
            .key(format!("shortcut-change-{id}"))
            .role("button")
            .label(format!(
                "Change the shortcut for {}, now {spoken}",
                spec.label
            ))
            .h(sp(t, 32.0))
            .min_w(sp(t, 64.0))
            .px(sp(t, 8.0))
            .gap(sp(t, 12.0))
            .center_y()
            .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
                begin(s, id, tx);
            }));
        button = ui::pressable(
            t,
            ui::rounded(t, button, t.radius_button).child(ui::grow()),
            rune::Color::TRANSPARENT,
            true,
        );
        button = if labels.is_empty() {
            button.child(ui::words(t, "Add", size::BODY, REGULAR, t.text_muted).a11y_hidden())
        } else {
            button.children(labels.iter().map(|label| ui::keycaps(t, label)))
        };
        line = line.child(button);
    }
    // The same shape with and without a problem, or the recorder would lose
    // the keyboard.
    let whole = col()
        .key(format!("shortcut-{id}"))
        .w_full()
        .child(line.key(format!("shortcut-line-{id}")));
    let Some(problem) = editor.problem.as_ref().filter(|_| recording) else {
        return whole;
    };
    let (text, buttons) = match problem {
        Problem::Wrong(message) => (message.clone(), None),
        Problem::Taken { chord, by } => {
            let text = format!("{} is used for “{}”.", chord_label(chord), action_label(by));
            let chord = chord.clone();
            let buttons = row()
                .gap(sp(t, 8.0))
                .child(ui::button(t, "shortcut-ask-keep", "Keep", Tone::Quiet, end))
                .child(ui::button(
                    t,
                    "shortcut-ask-replace",
                    "Replace",
                    Tone::Normal,
                    move |s, tx| {
                        bind(s, &chord, id);
                        end(s, tx);
                    },
                ));
            (text, Some(buttons))
        }
    };
    whole.child(
        row()
            .key("shortcut-problem")
            .role("alert")
            .label(text.clone())
            .w_full()
            .px(sp(t, 16.0))
            .pb(sp(t, 12.0))
            .gap(sp(t, 12.0))
            .center_y()
            .child(
                ui::words(t, text, size::BODY, REGULAR, t.danger)
                    .wrap()
                    .grow(1.0)
                    .min_w(0.0)
                    .a11y_hidden(),
            )
            .children(buttons),
    )
}

/// Everything at once, to read.
pub(super) fn overview(s: &State, t: &ThemeTokens) -> El {
    let mut lines: Vec<Vec<El>> = Vec::new();
    for (name, list) in groups("") {
        let mut block = vec![
            row()
                .h(sp(t, 32.0))
                .center_y()
                .child(ui::words(t, name, size::SMALL, STRONG, t.text_muted).role("heading")),
        ];
        for spec in list {
            let Some(keys) = keys::shortcut(&s.config, spec.id) else {
                continue;
            };
            block.push(
                row()
                    .w_full()
                    .h(sp(t, 30.0))
                    .gap(sp(t, 12.0))
                    .center_y()
                    .child(
                        ui::words(t, spec.label, size::BODY, REGULAR, t.text)
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .child(ui::keycaps(t, &keys)),
            );
        }
        if block.len() > 1 {
            lines.push(block);
        }
    }
    // Two columns of about the same length.
    let total: usize = lines.iter().map(Vec::len).sum();
    let (mut left, mut right, mut used) = (Vec::new(), Vec::new(), 0);
    for block in lines {
        let side = if used * 2 < total {
            &mut left
        } else {
            &mut right
        };
        used += block.len();
        side.push(col().w_full().children(block));
    }
    let side = |blocks: Vec<El>| {
        col()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .gap(sp(t, 12.0))
            .children(blocks)
    };
    let body = el()
        .key("shortcuts-scroll")
        .w_full()
        .max_h(480.0)
        .scroll(ScrollSpec::default())
        .child(
            row()
                .w_full()
                .gap(sp(t, 40.0))
                .items_start()
                .child(side(left))
                .child(side(right)),
        );
    let close = |s: &mut State, tx: &mut Tx| {
        s.parts.settings.overview = false;
        tx.motion(s.motion().standard());
    };
    let change = ui::button(
        t,
        "shortcuts-change",
        "Change shortcuts",
        Tone::Quiet,
        move |s, tx| {
            close(s, tx);
            s.navigate_active("solene://settings/shortcuts");
        },
    );
    let done = ui::button(t, "shortcuts-close", "Close", Tone::Normal, close);
    ui::dialog(
        t,
        "shortcuts",
        "Keyboard shortcuts",
        720.0,
        body,
        [change, done],
        close,
    )
}

pub(super) fn scene(s: &mut State) {
    s.parts.settings.keys = Editor {
        action: Some("tab.new"),
        seen: false,
        problem: Some(Problem::Taken {
            chord: "ctrl+w".into(),
            by: "tab.close".into(),
        }),
    };
}
