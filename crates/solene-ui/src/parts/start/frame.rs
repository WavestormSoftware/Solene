//! Puts the start page together: what lies behind, the field, the favourites,
//! the clock and the few words of a private window.

use rune::{Cx, El, PointerPress, Side, Tx, col, el, row};

use super::backdrop::{self, Ground, Kind, Trouble};
use super::favourites::{self, Menu};
use super::light::{Ink, Light, Place};
use super::moment::Moment;
use super::{field, search, sky, tiles, wave};
use crate::icons;
use crate::shell::{Shell, on, on_key, on_text, on1};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Tone, size, sp};

/// Room for the line above the field.
const TITLE: f32 = 44.0;

pub(crate) fn view(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let private = s.private_window;
    let root = el()
        .key("start")
        .role("region")
        .label(if private {
            "Private start page"
        } else {
            "Start page"
        })
        .w_full()
        .h_full()
        .min_h(0.0)
        .clip_rounded(0.0);
    // The size is known within the first frame, before anything is painted.
    let Some([w, h]) = cx.layout_size("start") else {
        return root;
    };
    let moment = s.parts.start.watch.moment();
    // A private window has its own look: a night without a moon.
    let night = s.dark_tokens(t);
    let t = if private { &night } else { t };
    let (light, place) = {
        let mut sky = moment.sky;
        if private {
            sky.elevation = -40.0;
        }
        let mut light = Light::new(&sky, t.dark);
        if private {
            (light.sun_shown, light.moon_shown) = (0.0, 0.0);
        }
        (light, Place::new(w, h, &moment.sky))
    };
    let kind = if private {
        Kind::Sky
    } else {
        backdrop::kind(s)
    };
    let image = &s.parts.start.image.loaded;
    // Without its picture the page still has the sky.
    let kind = match (kind, image) {
        (Kind::Image, Some(Err(_))) => Kind::Sky,
        _ => kind,
    };
    let drawn = t.square && t.grid_lines;
    let (behind, ground) = match kind {
        Kind::Plain => (None, Ground::Flat(t.page_card_bg)),
        Kind::Image => {
            let picture = image.as_ref().and_then(|loaded| loaded.as_ref().ok());
            let (el, ground) = backdrop::picture(picture);
            (Some(el), Ground::Flat(ground))
        }
        Kind::Sky if drawn => (
            Some(wave::view(t, &light, &place, private)),
            Ground::Wave(&place, t),
        ),
        Kind::Sky => (
            Some(sky::view(
                t,
                &light,
                &place,
                moment.sky.moon_cycle,
                cx.env().scale,
            )),
            Ground::Sky(&light, &place),
        ),
    };
    // Controls on a dark ground wear the dark theme.
    let glass = |ink: Ink| {
        if ink.is_light() {
            s.dark_tokens(t)
        } else {
            t.clone()
        }
    };
    let title = if private {
        Some("Private window")
    } else {
        s.config.on("start.greeting").then_some(moment.greeting)
    };
    let layout = Layout::new(w, h, title.is_some());
    let at = [layout.x, layout.y, layout.w];
    let on_field = glass(ink_on(
        t,
        &ground,
        [layout.x, layout.y, layout.w, field::HEIGHT],
    ));
    let mut root = root
        .hover_group_pointer()
        .on_background_press(on(|s: &mut State, tx: &mut Tx| {
            search::close(s, tx);
            tx.focus(search::FIELD, false);
        }))
        .on_key(on_key(search::type_ahead))
        .children(behind);
    if !private {
        root = root
            .on_drop_text(on_text(favourites::dropped))
            .on_secondary_press(on1(|s: &mut State, at: PointerPress, tx: &mut Tx| {
                favourites::show_menu(s, Menu::Page, Some([at.x, at.y]), tx);
            }))
            .children(foot(s, t, &moment, &ground, h));
    }
    root = root
        .children(title.map(|title| {
            let ink = ink_on(t, &ground, [layout.x, layout.y - TITLE, layout.w, 28.0]);
            let words = ui::words(t, title, size::TITLE, ui::MEDIUM, ink.color).role("heading");
            row()
                .absolute(layout.x, layout.y - TITLE)
                .size(layout.w, 28.0)
                .center()
                .child(plate(t, row().px(8.0), ink, 6.0).child(words))
        }))
        .child(field::field(s, &on_field, kind == Kind::Plain, at));
    if private {
        root = root.child(about_private(t, &ground, &layout, h));
    } else {
        if s.config.on("start.favourites") {
            let tall = tiles::height(layout.rows);
            let ink = ink_on(t, &ground, [layout.x, layout.tiles, layout.w, tall]);
            let plain = kind == Kind::Plain;
            root = root.child(tiles::view(s, &glass(ink), ink, plain, &layout));
        }
        root = root
            .child(customise(t, &ground, w, h))
            .children(match (backdrop::kind(s), image) {
                (Kind::Image, Some(Err(trouble))) => Some(missing(t, *trouble, w)),
                _ => None,
            });
    }
    root.children(field::list(s, &on_field, at, h - 12.0))
}

/// What a private window does and what it doesn't.
fn about_private(t: &ThemeTokens, ground: &Ground, layout: &Layout, h: f32) -> El {
    const FACTS: [(&str, &str); 2] = [
        (
            "Forgotten when you close it",
            "The pages you visited, your searches, cookies and site data.",
        ),
        (
            "Not hidden",
            "Websites, your internet provider and whoever runs your network can still see your visits. Files you download stay.",
        ),
    ];
    let room = (h - layout.tiles - 12.0).max(40.0);
    let narrow = layout.w < 440.0;
    let ink = ink_on(
        t,
        ground,
        [layout.x, layout.tiles, layout.w, room.min(150.0)],
    );
    let facts = FACTS.map(|(head, body)| {
        let fact = col()
            .min_w(0.0)
            .gap(4.0)
            .child(ui::words(t, head, size::BODY, ui::MEDIUM, ink.color))
            .child(
                ui::words(t, body, size::BODY, ui::REGULAR, ink.color)
                    .w_full()
                    .wrap(),
            );
        if narrow {
            fact.w_full()
        } else {
            fact.grow(1.0).w(0.0)
        }
    });
    let list = if narrow {
        col().gap(12.0)
    } else {
        row().gap(32.0)
    };
    let list = plate(t, list, ink, 8.0).w_full().children(facts);
    col()
        .key("start-private")
        .role("note")
        .label("About private windows")
        .absolute(layout.x, layout.tiles)
        .size(layout.w, room)
        .px(4.0)
        .scroll(rune::ScrollSpec::default())
        .child(list)
}

/// Opens the same menu as a right click. It shows when the pointer is on the
/// page or the keyboard is on the button.
fn customise(t: &ThemeTokens, ground: &Ground, w: f32, h: f32) -> El {
    const SIZE: f32 = 32.0;
    let edge = 16.0;
    let [x, y] = [w - SIZE - edge, h - SIZE - edge];
    let ink = ink_on(t, ground, [x, y, SIZE, SIZE]);
    let button = el()
        .key(CUSTOMISE)
        .role("button")
        .label("Customise start page")
        .absolute(x, y)
        .size(SIZE, SIZE)
        .center();
    let rest = if ink.is_light() {
        rune::Color::WHITE.alpha(0.12)
    } else {
        rune::Color::BLACK.alpha(0.08)
    };
    let button = ui::pressable(t, ui::rounded(t, button, 10.0), rest, true)
        .group_opacity(0.0, 1.0)
        .group_focus_within(CUSTOMISE)
        .on_press(on(|s: &mut State, tx: &mut Tx| {
            favourites::show_menu(s, Menu::Page, None, tx);
        }))
        .child(ui::glyph(&icons::SLIDERS_HORIZONTAL, 16.0, ink.color));
    ui::tooltip(t, button, "Customise".to_string(), None, Side::Left)
}

pub(super) const CUSTOMISE: &str = "start-customise";

/// Says why the picture isn't there. The sky stands in for it.
fn missing(t: &ThemeTokens, trouble: Trouble, w: f32) -> El {
    let text = match trouble {
        Trouble::Gone => "Your background picture was moved or deleted",
        Trouble::Unreadable => "Your background picture can't be opened",
    };
    let card = row()
        .key("start-missing")
        .role("status")
        .label(text)
        .max_w(w - 32.0)
        .py(6.0)
        .pl(sp(t, 12.0))
        .pr(6.0)
        .gap(sp(t, 12.0))
        .center_y()
        .fill(t.raised)
        .child(
            ui::words(t, text, size::BODY, ui::REGULAR, t.text)
                .min_w(0.0)
                .wrap(),
        )
        .child(ui::button(
            t,
            "start-missing-choose",
            "Choose another",
            Tone::Normal,
            favourites::choose_image,
        ));
    row()
        .absolute(0.0, 16.0)
        .w(w)
        .center()
        .child(ui::ring(t, ui::rounded(t, card, 10.0)))
}

/// Where the parts go on a page of this size.
pub(super) struct Layout {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Top of the favourites, how many go in a row and how many rows show.
    pub tiles: f32,
    pub columns: usize,
    pub rows: usize,
    /// How much of the next row shows when there are more.
    pub glimpse: f32,
}

impl Layout {
    pub(super) fn new(w: f32, h: f32, title: bool) -> Self {
        let wide = 580.0_f32.min(w - 48.0).max(200.0);
        let foot = if h < LOW { 74.0 } else { 118.0 };
        // Low windows still need room for a row of favourites and the clock.
        let gap = if h < LOW { 20.0 } else { 32.0 };
        let below = field::HEIGHT + gap;
        let y = (h * 0.36)
            .min(h - foot - below - tiles::TALL)
            .max(if title { TITLE + 8.0 } else { 12.0 })
            .round();
        let room = h - foot - y - below;
        let rows = (1..=tiles::MAX_ROWS)
            .rev()
            .find(|rows| tiles::height(*rows) <= room)
            .unwrap_or(1);
        Self {
            x: ((w - wide) / 2.0).round(),
            y,
            w: wide.round(),
            tiles: y + below,
            columns: ((wide / 72.0) as usize).clamp(2, 8),
            rows,
            glimpse: (room - tiles::height(rows)).clamp(2.0, 22.0),
        }
    }
}

/// Below this height everything moves closer together.
const LOW: f32 = 480.0;

/// The clock and the daylight, on the water.
fn foot(s: &State, t: &ThemeTokens, moment: &Moment, ground: &Ground, h: f32) -> Option<El> {
    let clock = s.config.on("start.clock");
    let note = match (&moment.daylight, s.config.on("start.daylight")) {
        (Some(note), true) if clock => format!("{}  ·  {note}", moment.date),
        (Some(note), true) => note.clone(),
        _ if clock => moment.date.clone(),
        _ => return None,
    };
    let low = h < LOW;
    let (time, line) = if low {
        (size::TITLE, 24.0)
    } else {
        (size::DISPLAY, 44.0)
    };
    let edge = sp(t, if low { 16.0 } else { 28.0 });
    let tall = if clock { line + 22.0 } else { 18.0 };
    let y = h - edge - tall;
    let ink = ink_on(t, ground, [edge, y, 280.0, tall]);
    Some(
        plate(t, col(), ink, 6.0)
            .key("start-foot")
            .absolute(edge, y)
            .gap(4.0)
            .children(clock.then(|| {
                ui::number(t, moment.time.clone(), time, ui::MEDIUM, ink.color)
                    .role("timer")
                    .label(moment.time.clone())
            }))
            .child(row().child(ui::number(t, note, size::BODY, ui::MEDIUM, ink.color))),
    )
}

/// What text needs behind it, where the ground alone isn't calm enough.
fn plate(t: &ThemeTokens, el: El, ink: Ink, radius: f32) -> El {
    if ink.plate.a > 0.0 {
        ui::rounded(t, el.fill(ink.plate), radius)
    } else {
        el
    }
}

/// The ink for text in this rectangle of the page.
fn ink_on(t: &ThemeTokens, ground: &Ground, [x, y, w, h]: [f32; 4]) -> Ink {
    let across = (w / 24.0).ceil().max(1.0) as usize;
    let down = (h / 16.0).ceil().max(1.0) as usize;
    let grounds: Vec<_> = (0..=across)
        .flat_map(|i| (0..=down).map(move |j| (i, j)))
        .map(|(i, j)| {
            let part = |k: usize, of: usize| k as f32 / of as f32;
            ground.at(x + w * part(i, across), y + h * part(j, down))
        })
        .collect();
    Ink::over(&grounds, t.dark)
}
