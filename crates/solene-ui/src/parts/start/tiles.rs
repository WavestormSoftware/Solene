//! The favorites below the search field, their menu and their form.

use rune::{
    Align, BackdropBlur, Color, El, Phase, PointerPress, ScrollSpec, Side, Tx, col, el, row,
};
use solene_store::Favorite;

use super::backdrop::{self, Kind};
use super::favorites::{self, Form, Held, Menu};
use super::frame::{CUSTOMIZE, Layout};
use super::light::Ink;
use crate::icons;
use crate::shell::{on, on_drag, on_key, on1};
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, Item, Mark, Tone, size, sp};

const TILE: f32 = 56.0;
const CORNER: f32 = 16.0;
/// Tile, gap and name.
pub(super) const TALL: f32 = TILE + 8.0 + 16.0;
const PITCH: f32 = TALL + 16.0;
pub(super) const MAX_ROWS: usize = 2;

pub(super) fn key(id: i64) -> String {
    format!("favorite-{id}")
}

/// Rows that fit above `bottom`, and how high they are together.
pub(super) fn height(rows: usize) -> f32 {
    rows as f32 * PITCH - (PITCH - TALL)
}

/// Rows that are on the page now, which the color of their names goes by.
pub(super) fn rows_shown(s: &State, layout: &Layout) -> usize {
    let kept = s.store.favorites().list().len() + s.parts.start.tiles.offered.len();
    (kept + 1).div_ceil(layout.columns).clamp(1, layout.rows)
}

struct Look<'a> {
    t: &'a ThemeTokens,
    ink: Ink,
    /// On the theme's own ground, where glass would not show.
    plain: bool,
    cell: f32,
}

impl Look<'_> {
    fn glass(&self) -> Color {
        if self.plain && !self.t.square {
            self.t.address_bg
        } else if self.t.square {
            crate::theme::blend(self.t.address_bg, self.t.page_card_bg).alpha(0.92)
        } else if self.ink.is_light() {
            Color::WHITE.alpha(0.16)
        } else {
            Color::WHITE.alpha(0.55)
        }
    }

    /// A tile with its name below, in the cell at `at`.
    fn tile(&self, name: &str, picture: El, [x, y]: [f32; 2]) -> El {
        let t = self.t;
        let glass = el()
            .size(TILE, TILE)
            .center()
            .fill(self.glass())
            .backdrop_blur(BackdropBlur::new(24.0).saturate(1.4))
            .group_scale(1.05)
            .child(picture);
        let glass = ui::rounded(t, glass, CORNER);
        let glass = if t.square {
            glass.border(1.0, t.address_border).group_border(t.accent)
        } else {
            ui::ring(t, glass)
        };
        let label = ui::plain(t, name, size::SMALL, ui::MEDIUM, self.ink.color);
        let label = super::frame::soft(label, self.ink, 6.0)
            .max_w(self.cell - 8.0)
            .truncate()
            .a11y_hidden();
        let label = row().h(16.0).px(3.0).center().child(label);
        let label = if self.ink.plate.a > 0.0 {
            ui::rounded(t, label.fill(self.ink.plate), 5.0)
        } else {
            label
        };
        col()
            .absolute(x, y)
            .size(self.cell, TALL)
            .gap(8.0)
            .items_center()
            .role("button")
            .label(name.to_string())
            .focusable(true)
            .press_on_return()
            .hover_group()
            .radius(ui::radius(t, CORNER))
            .child(glass)
            .child(label)
    }
}

fn picture(s: &State, t: &ThemeTokens, name: &str, url: &str) -> El {
    match s.site_icon(url) {
        Some(icon) => ui::favicon(t, Mark::Picture(&icon), 30.0),
        None => {
            let host = host_of_url(url);
            let mark = Mark::Letter {
                title: name,
                host: &host,
            };
            // The letter is the whole tile, not a box in a box.
            ui::rounded(t, ui::favicon(t, mark, TILE), CORNER)
        }
    }
}

pub(super) fn view(s: &State, t: &ThemeTokens, ink: Ink, plain: bool, layout: &Layout) -> El {
    let columns = layout.columns;
    let cell = layout.w / columns as f32;
    let look = Look {
        t,
        ink,
        plain,
        cell,
    };
    let list = s.store.favorites().list();
    let state = &s.parts.start.tiles;
    let offered = &state.offered;
    let kept = list.len() + offered.len();
    // The plus follows the last one. It waits for a hand near a full page, so
    // it doesn't count when the row is centered and never opens a row to scroll.
    let full = kept.div_ceil(columns);
    let adds = !kept.is_multiple_of(columns) || full < layout.rows;
    let rows = (kept + usize::from(adds)).div_ceil(columns);
    let count = kept + usize::from(list.is_empty());
    // One centered row, or a grid that lines up with the field.
    let shift = if count < columns {
        ((columns - count) as f32 * cell / 2.0).round()
    } else {
        0.0
    };
    let place = |at: usize| {
        [
            shift + (at % columns) as f32 * cell,
            (at / columns) as f32 * PITCH,
        ]
    };
    let held = state.drag.filter(|held| held.moving);
    let mut grid = el().w(layout.w).h(height(rows)).focus_group();
    for (at, entry) in list.iter().enumerate() {
        grid = grid.child(favorite(s, &look, entry, at, held, place, columns));
    }
    for (index, (name, url)) in offered.iter().enumerate() {
        let at = place(list.len() + index);
        grid = grid.child(offer(s, &look, index, name, url, at));
    }
    let plus = ui::glyph(&icons::PLUS, 18.0, ink.color);
    let add = look
        .tile("Add", plus, place(kept))
        .key("favorite-add")
        .label("Add favorite")
        .on_press(on(|s: &mut State, tx: &mut Tx| {
            favorites::show_form(s, None, tx);
        }));
    grid = grid.children(adds.then(|| {
        if list.is_empty() {
            add
        } else {
            // It only shows when the hand or the keyboard is near.
            add.group_opacity(0.0, 1.0)
                .group_focus_within("favorite-add")
        }
    }));
    let frame = el()
        .key("start-favorites")
        .role("group")
        .label("Favorites")
        .hover_group_pointer();
    if rows > layout.rows {
        // Room above for a tile that grows, below for a glimpse of the next row.
        let (above, below) = (8.0, layout.glimpse);
        frame
            .absolute(layout.x, layout.tiles - above)
            .size(layout.w, height(layout.rows) + above + below)
            .child(
                col()
                    .key("start-favorites-scroll")
                    .w_full()
                    .h_full()
                    .pt(above)
                    .pb(below)
                    .scroll(ScrollSpec::default())
                    // Only over the glimpse, never over the names above it.
                    .scroll_edge_fade(below.min(18.0))
                    .child(grid),
            )
    } else {
        frame
            .absolute(layout.x, layout.tiles)
            .size(layout.w, height(rows))
            .child(grid)
    }
}

fn favorite(
    s: &State,
    look: &Look,
    entry: &Favorite,
    at: usize,
    held: Option<Held>,
    place: impl Fn(usize) -> [f32; 2],
    columns: usize,
) -> El {
    let id = entry.id;
    let spot = match held {
        Some(held) if held.id == id => at,
        Some(held) if (held.from + 1..=held.to).contains(&at) => at - 1,
        Some(held) if (held.to..held.from).contains(&at) => at + 1,
        _ => at,
    };
    let [mut x, mut y] = place(spot);
    let in_hand = held.filter(|held| held.id == id);
    if let Some(held) = in_hand {
        (x, y) = (x + held.by[0], y + held.by[1]);
    }
    let grid = (columns, [look.cell, PITCH]);
    let tile = look
        .tile(
            &entry.title,
            picture(s, look.t, &entry.title, &entry.url),
            [x, y],
        )
        .key(key(id))
        .description(host_of_url(&entry.url))
        .on_press(on(move |s: &mut State, tx: &mut Tx| {
            // The drag handler takes the pointer; this is the keyboard.
            if tx.by_keys() {
                favorites::open(s, id, tx);
            }
        }))
        .on_drag(on_drag(move |s, drag, tx| {
            if drag.phase == Phase::Move && s.parts.start.tiles.drag.is_none() {
                return;
            }
            favorites::drag(s, id, grid, drag, tx);
        }))
        .on_middle_press(on(move |s: &mut State, _tx: &mut Tx| {
            favorites::open_in_tab(s, id);
        }))
        .on_secondary_press(on1(move |s: &mut State, at: PointerPress, tx: &mut Tx| {
            favorites::show_menu(s, Menu::Tile(id), Some([at.x, at.y]), tx);
        }))
        .on_key(on_key(move |s: &mut State, event, tx: &mut Tx| {
            favorites::key(s, id, event, tx)
        }));
    if in_hand.is_some() {
        tile.instant_changes().raise()
    } else {
        tile
    }
}

/// A site from the history: a click opens it, the plus keeps it.
fn offer(s: &State, look: &Look, index: usize, name: &str, url: &str, at: [f32; 2]) -> El {
    let t = look.t;
    let target = url.to_string();
    let badge = el()
        .key(format!("favorite-offer-{index}-add"))
        .role("button")
        .label(format!("Add {name} to favorites"))
        .absolute(look.cell / 2.0 + TILE / 2.0 - 14.0, -6.0)
        .size(20.0, 20.0)
        .center();
    let badge = ui::pressable(t, ui::rounded(t, badge, 10.0), t.raised, true)
        .box_shadow(ui::shadow(1.0, 4.0, 0.0, 0.25))
        .on_press(on(move |s: &mut State, tx: &mut Tx| {
            favorites::add_offered(s, index, tx);
        }))
        .child(ui::glyph(&icons::PLUS, 12.0, t.text));
    let badge = ui::tooltip(t, badge, "Add to favorites".to_string(), None, Side::Top);
    look.tile(name, picture(s, t, name, url).opacity(0.85), at)
        .key(format!("favorite-offer-{index}"))
        .description("Often visited")
        .on_press(on(move |s: &mut State, tx: &mut Tx| {
            favorites::visit(s, &target, tx);
        }))
        .child(badge)
}

/// The menu of a favorite.
fn tile_menu(s: &State, t: &ThemeTokens, id: i64) -> Option<El> {
    let list = s.store.favorites().list();
    let at = list.iter().position(|entry| entry.id == id)?;
    let run = |act: fn(&mut State, i64, &mut Tx)| {
        move |s: &mut State, tx: &mut Tx| {
            favorites::close_menu(s, tx);
            act(s, id, tx);
        }
    };
    let last = at + 1 == list.len();
    Some(
        ui::Menu::new(t, "favorite-menu")
            .width(228.0)
            .item(
                Item::new("favorite-open", "Open").icon(&icons::ARROW_RIGHT),
                run(favorites::open),
            )
            .item(
                Item::new("favorite-open-tab", "Open in new tab").icon(&icons::PLUS),
                run(|s, id, _| favorites::open_in_tab(s, id)),
            )
            .line()
            .item(
                Item::new("favorite-left", "Move left")
                    .icon(&icons::ARROW_LEFT)
                    .keys("Shift+Left")
                    .enabled(at > 0),
                run(|s, id, tx| favorites::shift(s, id, -1, tx)),
            )
            .item(
                Item::new("favorite-right", "Move right")
                    .icon(&icons::ARROW_RIGHT)
                    .keys("Shift+Right")
                    .enabled(!last),
                run(|s, id, tx| favorites::shift(s, id, 1, tx)),
            )
            .line()
            .item(
                Item::new("favorite-edit", "Edit").icon(&icons::PENCIL),
                run(|s, id, tx| favorites::show_form(s, Some(id), tx)),
            )
            .item(
                Item::new("favorite-remove", "Remove")
                    .icon(&icons::TRASH_2)
                    .keys("Delete")
                    .danger(),
                run(favorites::remove),
            )
            .build(),
    )
}

/// The menu of the page itself.
fn page_menu(s: &State, t: &ThemeTokens) -> El {
    let kind = backdrop::kind(s);
    let mut menu = ui::Menu::new(t, "start-menu")
        .width(232.0)
        .title("Background");
    for (key, name, which) in [("sky", "Sky", Kind::Sky), ("plain", "Plain", Kind::Plain)] {
        menu = menu.check(format!("start-{key}"), name, kind == which, move |s, tx| {
            favorites::close_menu(s, tx);
            favorites::set(s, "start.background", key, tx);
        });
    }
    menu = menu
        .check(
            "start-choose",
            "Choose image...",
            kind == Kind::Image,
            |s, tx| {
                favorites::close_menu(s, tx);
                favorites::choose_image(s, tx);
            },
        )
        .line()
        .title("Show");
    for (key, name) in [
        ("start.clock", "Clock"),
        ("start.daylight", "Sunrise and sunset"),
        ("start.greeting", "Greeting"),
        ("start.favorites", "Favorites"),
    ] {
        // The menu stays open: people often change more than one.
        menu = menu.check(key, name, s.config.on(key), move |s, tx| {
            let now = !s.config.on(key);
            favorites::set(s, key, now, tx);
        });
    }
    menu.line()
        .item(
            Item::new("start-settings", "Open settings").icon(&icons::SETTINGS),
            |s, tx| {
                favorites::close_menu(s, tx);
                s.open_settings_page();
            },
        )
        .build()
}

/// What lies above the window.
pub(super) fn overlays(s: &State, t: &ThemeTokens) -> Vec<El> {
    let tiles = &s.parts.start.tiles;
    let mut all = Vec::new();
    if let Some((menu, at)) = tiles.menu {
        let (menu, owner) = match menu {
            Menu::Tile(id) => (tile_menu(s, t, id), key(id)),
            Menu::Page => (Some(page_menu(s, t)), CUSTOMIZE.to_string()),
        };
        all.extend(menu.map(|menu| {
            let menu = menu.modal_tx(true, on(favorites::close_menu));
            match at {
                Some([x, y]) => {
                    let point = [x, y, 1.0, 1.0];
                    menu.anchored_rect_fit(point, Side::Bottom, Align::Start, 2.0)
                }
                None if owner == CUSTOMIZE => menu.anchored_fit(owner, Side::Top, Align::End, 6.0),
                None => menu.anchored_fit(owner, Side::Bottom, Align::Center, 4.0),
            }
        }));
    }
    if let Some(form) = &tiles.form {
        all.push(form_view(t, form));
    }
    all
}

fn slot(s: &mut State, pick: fn(&mut Form) -> &mut rune::TextEdit) -> &mut rune::TextEdit {
    let tiles = &mut s.parts.start.tiles;
    match &mut tiles.form {
        Some(form) => pick(form),
        None => &mut tiles.nowhere,
    }
}

fn form_view(t: &ThemeTokens, form: &Form) -> El {
    let keys = |s: &mut State, event: &rune::KeyEvent, tx: &mut Tx| {
        if ui::is_enter(event) {
            favorites::save_form(s, tx);
            return true;
        }
        false
    };
    let field = |name: &'static str, field: El| {
        col()
            .w_full()
            .gap(sp(t, 6.0))
            .child(ui::words(t, name, size::SMALL, ui::MEDIUM, t.text_secondary).a11y_hidden())
            .child(field)
    };
    let address = ui::Field::new("favorite-address", "Address", &form.address)
        .hint("example.com")
        .error(form.wrong.then_some("Type an address such as example.com"))
        .build(
            t,
            |s| slot(s, |form| &mut form.address),
            |s, _| {
                if let Some(form) = &mut s.parts.start.tiles.form {
                    form.wrong = false;
                }
            },
            keys,
        );
    let name = ui::Field::new("favorite-name", "Name", &form.name)
        .hint("Optional")
        .build(t, |s| slot(s, |form| &mut form.name), |_, _| {}, keys);
    let (title, save) = match form.id {
        Some(_) => ("Edit favorite", "Save"),
        None => ("Add favorite", "Add"),
    };
    let ready = !form.address.text.trim().is_empty();
    ui::dialog(
        t,
        "favorite-form",
        title,
        380.0,
        col()
            .w_full()
            .gap(sp(t, 14.0))
            .child(field("Address", address))
            .child(field("Name", name)),
        [
            ui::button(
                t,
                "favorite-cancel",
                "Cancel",
                Tone::Normal,
                favorites::close_form,
            ),
            ui::button_if(
                t,
                "favorite-save",
                save,
                Tone::Primary,
                ready,
                favorites::save_form,
            ),
        ],
        favorites::close_form,
    )
}
