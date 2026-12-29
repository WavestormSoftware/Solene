//! The toolbar editor: drag buttons between the two sides and the shelf of
//! unused ones. Every button lies at a place that is computed, so the others
//! make room while one is in the hand.

use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, Tx, col, el, row};
use solene_core::Config;

use crate::parts::toolbar::{BUTTONS, button_picture};
use crate::shell::{on_drag, on_key};
use crate::state::{State, toolbar_available_items, toolbar_item_label};
use crate::theme::ThemeTokens;
use crate::ui::{self, REGULAR, Tone, size};

const CELL: f32 = 40.0;
const CHIP: f32 = 34.0;
const COLUMNS: usize = 13;
const LABEL: f32 = 26.0;
const PAD: f32 = 8.0;
const GAP: f32 = 16.0;
const SLOP: f32 = 4.0;
const SHELVES: [&str; 3] = [
    "Left of the address",
    "Right of the address",
    "Not on the toolbar",
];

type Shelves = [Vec<String>; 3];

#[derive(Default)]
pub(super) struct Editor {
    held: Option<Held>,
}

struct Held {
    name: String,
    shelves: Shelves,
    /// Where the chip was and where the pointer went down.
    from: (f32, f32),
    start: [f32; 2],
    by: [f32; 2],
    moving: bool,
}

fn stored(config: &Config) -> Shelves {
    let known = |list: &[String]| {
        list.iter()
            .filter(|name| BUTTONS.iter().any(|(id, _)| id == name))
            .cloned()
            .collect()
    };
    [
        known(&config.toolbar.left),
        known(&config.toolbar.right),
        toolbar_available_items(config)
            .into_iter()
            .map(String::from)
            .collect(),
    ]
}

fn shelf_height(count: usize) -> f32 {
    count.div_ceil(COLUMNS).max(1) as f32 * CELL + PAD * 2.0
}

/// The top of each shelf's surface, and the end of the last.
fn tops(shelves: &Shelves) -> [f32; 4] {
    let mut at = LABEL;
    let mut all = [0.0; 4];
    for (index, shelf) in shelves.iter().enumerate() {
        all[index] = at;
        at += shelf_height(shelf.len()) + GAP + LABEL;
    }
    all[3] = at - GAP - LABEL;
    all
}

fn place(top: f32, index: usize) -> (f32, f32) {
    let inset = PAD + (CELL - CHIP) / 2.0;
    (
        inset + (index % COLUMNS) as f32 * CELL,
        top + inset + (index / COLUMNS) as f32 * CELL,
    )
}

fn find(shelves: &Shelves, name: &str) -> Option<(usize, usize)> {
    shelves
        .iter()
        .enumerate()
        .find_map(|(shelf, list)| Some((shelf, list.iter().position(|one| one == name)?)))
}

/// The menu holds everything else, so it stays on the toolbar.
fn may_go(name: &str, shelf: usize) -> bool {
    shelf != 2 || name != "menu"
}

fn put(shelves: &mut Shelves, name: &str, shelf: usize, index: usize) {
    if !may_go(name, shelf) {
        return;
    }
    for list in shelves.iter_mut() {
        list.retain(|one| one != name);
    }
    let list = &mut shelves[shelf];
    list.insert(index.min(list.len()), name.to_string());
}

fn save(s: &mut State, shelves: Shelves, tx: &mut Tx) {
    let [left, right, _] = shelves;
    s.update_settings(|config| {
        config.toolbar.left = left;
        config.toolbar.right = right;
    });
    tx.motion(s.motion().standard());
}

fn drag(s: &mut State, name: &str, drag: &mut Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {
            let shelves = stored(&s.config);
            let Some((shelf, index)) = find(&shelves, name) else {
                return;
            };
            let from = place(tops(&shelves)[shelf], index);
            s.parts.settings.bar.held = Some(Held {
                name: name.to_string(),
                shelves,
                from,
                start: drag.window,
                by: [0.0; 2],
                moving: false,
            });
        }
        Phase::Up => {
            let Some(held) = s.parts.settings.bar.held.take() else {
                return;
            };
            if held.moving && !drag.cancelled {
                save(s, held.shelves, tx);
            }
            tx.motion(s.motion().standard());
        }
        _ => {
            let motion = s.motion().standard();
            let Some(held) = &mut s.parts.settings.bar.held else {
                return;
            };
            held.by = [
                drag.window[0] - held.start[0],
                drag.window[1] - held.start[1],
            ];
            held.moving |= held.by[0].hypot(held.by[1]) > SLOP;
            if !held.moving {
                return;
            }
            let x = held.from.0 + held.by[0] + CHIP / 2.0;
            let y = held.from.1 + held.by[1] + CHIP / 2.0;
            let tops = tops(&held.shelves);
            // The space between two shelves belongs to the lower one.
            let shelf = (0..3)
                .find(|&at| y < tops[at] + shelf_height(held.shelves[at].len()))
                .unwrap_or(2);
            let row = ((y - tops[shelf] - PAD) / CELL).floor().max(0.0) as usize;
            let column = ((x - PAD) / CELL).floor().clamp(0.0, COLUMNS as f32 - 1.0) as usize;
            let before = find(&held.shelves, name);
            put(&mut held.shelves, name, shelf, row * COLUMNS + column);
            if find(&held.shelves, name) != before {
                tx.motion(motion);
            }
        }
    }
}

fn key(s: &mut State, name: &str, event: &KeyEvent, tx: &mut Tx) -> bool {
    let mut shelves = stored(&s.config);
    let Some((shelf, index)) = find(&shelves, name) else {
        return false;
    };
    let (shelf, index) = match event.key {
        Key::Left if index > 0 => (shelf, index - 1),
        Key::Right => (shelf, index + 1),
        Key::Up if shelf > 0 => (shelf - 1, usize::MAX),
        Key::Down if shelf < 2 => (shelf + 1, usize::MAX),
        Key::Delete | Key::Backspace if shelf < 2 => (2, usize::MAX),
        _ => return false,
    };
    put(&mut shelves, name, shelf, index);
    save(s, shelves, tx);
    true
}

pub(super) fn editor(s: &State, t: &ThemeTokens) -> El {
    let held = s
        .parts
        .settings
        .bar
        .held
        .as_ref()
        .filter(|held| held.moving);
    let now;
    let shelves = match held {
        Some(held) => &held.shelves,
        None => {
            now = stored(&s.config);
            &now
        }
    };
    let tops = tops(shelves);
    let mut board = el()
        .key("toolbar-editor")
        .role("group")
        .label("Toolbar buttons")
        .w_full()
        .h(tops[3]);
    for (at, title) in SHELVES.iter().enumerate() {
        let shelf = el()
            .key(format!("toolbar-shelf-{at}"))
            .absolute(0.0, tops[at])
            .w_full()
            .h(shelf_height(shelves[at].len()))
            .fill(t.text.alpha(if at == 2 { 0.0 } else { 0.045 }));
        let shelf = ui::rounded(t, shelf, t.radius_card);
        let shelf = if at == 2 {
            shelf.border(1.0, t.divider)
        } else {
            shelf
        };
        board = board
            .child(
                ui::section_title(t, *title)
                    .key(format!("toolbar-title-{at}"))
                    .absolute(0.0, tops[at] - LABEL),
            )
            .child(shelf);
    }
    // Always in the same order, so that a button keeps its element while it
    // moves. The one in the hand comes last, on top.
    let last = held.map(|held| held.name.as_str());
    let order = BUTTONS.iter().map(|(name, _)| *name);
    let order = order
        .clone()
        .filter(|name| Some(*name) != last)
        .chain(order.filter(|name| Some(*name) == last));
    for name in order {
        let Some((shelf, index)) = find(shelves, name) else {
            continue;
        };
        let (mut x, mut y) = place(tops[shelf], index);
        let in_hand = held.filter(|held| held.name == name);
        if let Some(held) = in_hand {
            (x, y) = (held.from.0 + held.by[0], held.from.1 + held.by[1]);
        }
        let title = toolbar_item_label(name);
        let on_bar = shelf < 2;
        let chip = row()
            .key(format!("toolbar-chip-{name}"))
            .role("button")
            .label(title.clone())
            .description(if on_bar {
                "On the toolbar. Arrow keys move it, Delete takes it off."
            } else {
                "Not on the toolbar. The up arrow puts it there."
            })
            .size(CHIP, CHIP)
            .center()
            .focusable(true)
            .cursor(Cursor::Grab)
            .on_key(on_key(move |s, event, tx| key(s, name, event, tx)))
            .on_drag(on_drag(move |s, d, tx| drag(s, name, d, tx)));
        let chip = ui::rounded(t, chip, t.radius_button);
        let chip = if in_hand.is_some() {
            chip.fill(t.raised)
                .box_shadow(ui::shadow(6.0, 16.0, -2.0, 0.35))
                .scale(1.08)
        } else {
            chip.fill(if t.dark { t.control_hover } else { t.raised })
                .hover(t.control_pressed)
        };
        let ink = if on_bar { t.text } else { t.text_secondary };
        let chip = chip.child(ui::glyph(button_picture(name), ui::ICON, ink));
        let chip = if in_hand.is_some() {
            chip
        } else {
            ui::tooltip(t, chip, title, None, rune::Side::Top)
        };
        board = board.child(
            el().key(format!("toolbar-place-{name}"))
                .absolute(x, y)
                .size(CHIP, CHIP)
                .child(chip),
        );
    }
    let changed = !s.config.is_default("toolbar.left") || !s.config.is_default("toolbar.right");
    let foot = row()
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            ui::words(
                t,
                "Drag buttons to where you want them.",
                size::SMALL,
                REGULAR,
                t.text_muted,
            )
            .grow(1.0),
        )
        .child(ui::button_if(
            t,
            "toolbar-reset",
            "Reset",
            Tone::Quiet,
            changed,
            |s, tx| {
                s.update_settings(|config| {
                    config.reset("toolbar.left");
                    config.reset("toolbar.right");
                });
                tx.motion(s.motion().standard());
            },
        ));
    col().w_full().gap(12.0).child(board).child(foot)
}
