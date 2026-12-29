//! Three design directions for the phase 5 polish, as real Rune scenes on fake data.
//!
//! `cargo run -p solene-ui --example directions` opens a window: 1/2/3 picks the
//! direction, arrows change the time of day, `d` toggles dark, `s` cycles screens.
//! `DIR=a|b|c SCREEN=main|start|suggest|menu|settings DARK=1 HOUR=18.4` sets the start.

use std::f32::consts::PI;

use rune::shape::{LineCap, Shape};
use rune::{
    AppSpec, BackdropBlur, Color, Cx, El, Icon, Key, KeyEvent, Shadow, Span, TextStyle, Tx, canvas,
    col, el, icon, rich, row, text,
};

macro_rules! ic {
    ($n:ident, $f:literal) => {
        static $n: Icon = Icon::svg(
            stringify!($n),
            include_str!(concat!("../assets/icons/", $f, ".svg")),
        );
    };
}
ic!(PANEL, "panel-left");
ic!(BACK, "arrow-left");
ic!(FWD, "arrow-right");
ic!(RELOAD, "rotate-cw");
ic!(LOCK, "lock");
ic!(GLOBE, "globe");
ic!(STAR, "star");
ic!(PUZZLE, "puzzle");
ic!(DOTS, "ellipsis");
ic!(MIN, "minus");
ic!(MAX, "square");
ic!(CLOSE, "x");
ic!(PLUS, "plus");
ic!(GEAR, "settings");
ic!(SHIELD, "shield");
ic!(SEARCH, "search");
ic!(CLOCK, "clock");
ic!(COPY, "copy");
ic!(INFO, "info");
static LOGO: Icon = Icon::svg(
    "logo",
    include_str!("../../../solene-logos/icon-only/solene-icon-sunset.svg"),
);

#[derive(Clone, Copy, PartialEq)]
enum Dir {
    Horizon,
    Meridian,
    Strata,
}
#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Main,
    Start,
    Suggest,
    Menu,
    Settings,
}
const SCREENS: [Screen; 5] = [
    Screen::Main,
    Screen::Start,
    Screen::Suggest,
    Screen::Menu,
    Screen::Settings,
];

struct State {
    dir: Dir,
    screen: Screen,
    dark: bool,
    hour: f32,
    bare: bool,
}

fn init() -> State {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    State {
        dir: match var("DIR").as_str() {
            "b" => Dir::Meridian,
            "c" => Dir::Strata,
            _ => Dir::Horizon,
        },
        screen: match var("SCREEN").as_str() {
            "start" => Screen::Start,
            "suggest" => Screen::Suggest,
            "menu" => Screen::Menu,
            "settings" => Screen::Settings,
            _ => Screen::Main,
        },
        dark: var("DARK") == "1",
        hour: var("HOUR").parse().unwrap_or(18.35),
        bare: var("BARE") == "1",
    }
}

fn on_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    match &event.key {
        Key::Left => s.hour = (s.hour - 0.25).rem_euclid(24.0),
        Key::Right => s.hour = (s.hour + 0.25).rem_euclid(24.0),
        Key::Text(text) => match text.as_str() {
            "1" => s.dir = Dir::Horizon,
            "2" => s.dir = Dir::Meridian,
            "3" => s.dir = Dir::Strata,
            "d" => s.dark = !s.dark,
            "s" => {
                let at = SCREENS.iter().position(|x| *x == s.screen).unwrap_or(0);
                s.screen = SCREENS[(at + 1) % SCREENS.len()];
            }
            _ => return false,
        },
        _ => return false,
    }
    tx.animated();
    true
}

// ---------------------------------------------------------------- colour

fn hex(v: u32) -> Color {
    Color::srgb(v)
}
fn mix(a: Color, b: Color, k: f32) -> Color {
    let f = |x: f32, y: f32| x + (y - x) * k;
    Color {
        r: f(a.r, b.r),
        g: f(a.g, b.g),
        b: f(a.b, b.b),
        a: f(a.a, b.a),
    }
}

struct Look {
    dir: Dir,
    dark: bool,
    shell: Color,
    page: Color,
    raised: Color,
    well: Color,
    hover: Color,
    active: Color,
    line: Color,
    ink: Color,
    ink2: Color,
    ink3: Color,
    accent: Color,
    stroke: f32,
    icon: f32,
}

fn look(dir: Dir, dark: bool) -> Look {
    let k = |d: u32, l: u32| hex(if dark { d } else { l });
    let over = |a: f32, b: f32| {
        if dark {
            Color::WHITE.alpha(a)
        } else {
            Color::BLACK.alpha(b)
        }
    };
    let base = Look {
        dir,
        dark,
        shell: k(0x161617, 0xebebea),
        page: k(0x1f1f20, 0xffffff),
        raised: k(0x2a2a2b, 0xffffff),
        well: over(0.07, 0.055),
        hover: over(0.06, 0.045),
        active: k(0x2f2f31, 0xffffff),
        line: over(0.09, 0.09),
        ink: k(0xf2f2f0, 0x1a1a1a),
        ink2: k(0xb0b0ae, 0x565654),
        ink3: k(0x8e8e8c, 0x6b6b69),
        accent: k(0xff8a5c, 0xc4481f),
        stroke: 1.5,
        icon: 16.0,
    };
    match dir {
        Dir::Horizon => base,
        Dir::Meridian => Look {
            shell: k(0x0f0f10, 0xfafaf8),
            page: k(0x0f0f10, 0xfafaf8),
            raised: k(0x19191a, 0xffffff),
            active: Color::TRANSPARENT,
            line: over(0.15, 0.15),
            stroke: 1.25,
            icon: 15.0,
            ..base
        },
        Dir::Strata => Look {
            shell: k(0x1a1a1c, 0xf0f0f0).alpha(if dark { 0.66 } else { 0.58 }),
            page: k(0x1c1c1e, 0xffffff),
            raised: k(0x2c2c2f, 0xffffff).alpha(if dark { 0.72 } else { 0.78 }),
            well: over(0.09, 0.05),
            active: over(0.14, 0.0).alpha(if dark { 0.14 } else { 0.0 }),
            stroke: 1.75,
            icon: 17.0,
            ..base
        },
    }
}

// ---------------------------------------------------------------- small parts

fn t(s: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(s.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}
fn num(s: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    t(s, size, weight, color).font_features([(*b"tnum", 1)])
}
fn ico(l: &Look, i: &'static Icon, size: f32, color: Color) -> El {
    icon(i, size)
        .icon_stroke_scale(l.stroke * 24.0 / (size * 2.0))
        .color(color)
}
fn shadow(y: f32, blur: f32, spread: f32, a: f32) -> Shadow {
    Shadow {
        x: 0.0,
        y,
        blur,
        spread,
        color: Color::BLACK.alpha(a),
        inset: false,
    }
}
fn ring(l: &Look, e: El) -> El {
    // One hairline just outside the surface; it can never double with a border.
    e.box_shadow(Shadow {
        x: 0.0,
        y: 0.0,
        blur: 0.0,
        spread: 0.5,
        color: if l.dark {
            Color::WHITE.alpha(0.16)
        } else {
            Color::BLACK.alpha(0.13)
        },
        inset: false,
    })
}
fn popover(l: &Look, e: El, r: f32) -> El {
    let e = e.radius(r).continuous_corners();
    match l.dir {
        Dir::Horizon => ring(l, e.fill(l.raised))
            .box_shadow(shadow(2.0, 6.0, 0.0, 0.08))
            .box_shadow(shadow(16.0, 40.0, -8.0, if l.dark { 0.55 } else { 0.22 })),
        Dir::Meridian => ring(l, e.fill(l.raised)).box_shadow(shadow(
            6.0,
            18.0,
            -6.0,
            if l.dark { 0.5 } else { 0.16 },
        )),
        Dir::Strata => ring(
            l,
            e.fill(l.raised)
                .backdrop_blur(BackdropBlur::new(28.0).saturate(1.6)),
        )
        .box_shadow(shadow(18.0, 50.0, -10.0, if l.dark { 0.55 } else { 0.28 })),
    }
}
fn button(l: &Look, key: &str, i: &'static Icon, size: f32, r: f32, dim: bool) -> El {
    el().key(key.to_string())
        .role("button")
        .label(key.to_string())
        .size(size, size)
        .center()
        .radius(r)
        .continuous_corners()
        .fill(Color::TRANSPARENT)
        .hover(l.hover)
        .press(l.well)
        .press_scale(0.94)
        .child(ico(
            l,
            i,
            l.icon,
            if dim { l.ink3.alpha(0.5) } else { l.ink2 },
        ))
}
fn grow() -> El {
    el().grow(1.0)
}
fn rule_x(l: &Look) -> El {
    rune::rule(1.0, l.line).w_full()
}

/// Stand-in site icons: simple marks, no real brands.
fn favicon(kind: usize, size: f32) -> El {
    let (bg, letter) = [
        (0x2f3a56, "A"),
        (0x17181a, "◆"),
        (0xd9482b, "N"),
        (0x2c7a5b, "f"),
        (0x5b4bd6, "∿"),
        (0xe0a526, "M"),
        (0x356fc4, "R"),
        (0x9a3a6b, "k"),
    ][kind % 8];
    el().size(size, size)
        .center()
        .radius(size * 0.26)
        .continuous_corners()
        .fill(hex(bg))
        .child(t(letter, size * 0.6, 600.0, Color::WHITE))
}

// ---------------------------------------------------------------- sky

struct Sky {
    top: Color,
    mid: Color,
    low: Color,
    sun_a: Color,
    sun_b: Color,
    altitude: f32,
    across: f32,
    day: bool,
}

fn sky(hour: f32, dark: bool) -> Sky {
    const KEYS: [(f32, u32, u32, u32); 11] = [
        (0.0, 0x070a13, 0x0d1322, 0x182136),
        (4.8, 0x0c1326, 0x1f2743, 0x4a4160),
        (6.4, 0x3b4f7e, 0x9d86a0, 0xf2b592),
        (7.6, 0x6e96c2, 0xb9cbd9, 0xf6dfc3),
        (12.0, 0x5b91c6, 0x9cc0de, 0xd9e7ee),
        (16.0, 0x6394c0, 0xb1c8d8, 0xeee0c8),
        (17.6, 0x5673a6, 0xc4a5a8, 0xf8c793),
        (18.5, 0x34416f, 0xae6f82, 0xf7a56c),
        (19.6, 0x1c2347, 0x54426b, 0xb8667a),
        (21.0, 0x0c1224, 0x161e36, 0x2c3150),
        (24.0, 0x070a13, 0x0d1322, 0x182136),
    ];
    let at = KEYS.iter().rposition(|k| k.0 <= hour).unwrap_or(0).min(9);
    let (a, b) = (KEYS[at], KEYS[at + 1]);
    let k = ((hour - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
    let k = k * k * (3.0 - 2.0 * k);
    let day = (6.5..=18.5).contains(&hour);
    // Dark theme keeps the hour but turns the light down.
    let dim = |c: Color| {
        if dark && day {
            mix(c, hex(0x0a0d16), 0.42)
        } else {
            c
        }
    };
    let phase = if day {
        (hour - 6.5) / 12.0
    } else {
        (hour - 18.5).rem_euclid(24.0) / 12.0
    };
    let low_sun = 1.0 - (phase * PI).sin();
    Sky {
        top: dim(mix(hex(a.1), hex(b.1), k)),
        mid: dim(mix(hex(a.2), hex(b.2), k)),
        low: dim(mix(hex(a.3), hex(b.3), k)),
        sun_a: if day {
            mix(hex(0xfff6df), hex(0xffc95a), low_sun)
        } else {
            hex(0xe9ecf4)
        },
        sun_b: if day {
            mix(hex(0xffeab8), hex(0xff7a3d), low_sun)
        } else {
            hex(0xb9c0d2)
        },
        altitude: (phase * PI).sin(),
        // Slow near the horizon, quick overhead: the disc stays clear of the search field.
        across: 0.5 - 0.385 * (phase * PI).cos(),
        day,
    }
}

/// The signature. The horizon is the split in the logo. The disc rises above it
/// and its reflection sits below, shifted to the right. At sunrise and sunset
/// the two halves meet the line and the sky draws the Solene mark.
fn sky_view(w: f32, h: f32, hour: f32, dark: bool, d: f32) -> El {
    let s = sky(hour, dark);
    let line = (h * 0.70).round();
    let cx = w * s.across;
    let d = if s.day { d } else { d * 0.62 };
    let cy = line - s.altitude.powf(0.55) * (line - d * 0.5 - 40.0);
    let gap = d * 0.035;
    let glow = d * 3.4;
    let glow_color = if s.day { s.sun_b } else { hex(0x9fb0d8) };
    let sea_top = mix(s.low, s.top, 0.42);
    let sea_low = mix(s.top, Color::BLACK, 0.45);
    let mut above = el()
        .absolute(0.0, 0.0)
        .size(w, line - gap)
        .clip_rounded(0.0)
        .linear_gradient(PI, [(0.0, s.top), (0.58, s.mid), (1.0, s.low)]);
    if !s.day {
        for i in 0..46u32 {
            let r = |n: u32| {
                let mut v = (i * 5 + n).wrapping_mul(0x9e37_79b9);
                v = (v ^ (v >> 15)).wrapping_mul(0x85eb_ca6b);
                ((v ^ (v >> 13)) % 4096) as f32 / 4096.0
            };
            let size = 1.0 + r(3) * 0.8;
            above = above.child(
                el().absolute(r(1) * w, r(2) * line * 0.8)
                    .size(size, size)
                    .radius(1.0)
                    .fill(Color::WHITE.alpha(0.12 + 0.4 * r(4) * r(4))),
            );
        }
    }
    above = above
        .child(
            el().absolute(cx - glow, cy - glow)
                .size(glow * 2.0, glow * 2.0)
                .radial_gradient(
                    [0.5, 0.5],
                    glow,
                    [
                        (0.0, glow_color.alpha(if s.day { 0.55 } else { 0.16 })),
                        (0.35, glow_color.alpha(if s.day { 0.18 } else { 0.05 })),
                        (1.0, glow_color.alpha(0.0)),
                    ],
                ),
        )
        .child(
            el().key("sun")
                .absolute(cx - d / 2.0, cy - d / 2.0)
                .size(d, d)
                .radius(d / 2.0)
                .linear_gradient(PI * 0.72, [(0.0, s.sun_a), (1.0, s.sun_b)]),
        );
    let strength = (1.0 - s.altitude).powf(1.8) * if s.day { 0.95 } else { 0.4 };
    let (ra, rb) = if s.day {
        (hex(0xff5c5c), hex(0xff2e93))
    } else {
        (hex(0xc3cae0), hex(0x8f99b8))
    };
    let sea = el()
        .absolute(0.0, line + gap)
        .size(w, h - line - gap)
        .clip_rounded(0.0)
        .linear_gradient(PI, [(0.0, sea_top), (1.0, sea_low)])
        .child(
            el().absolute(cx - d / 2.0 + d * 0.27, (line - cy) * 0.4 - d / 2.0)
                .size(d, d)
                .radius(d / 2.0)
                .linear_gradient(
                    PI * 0.72,
                    [(0.0, ra.alpha(strength)), (1.0, rb.alpha(strength * 0.9))],
                ),
        );
    el().size(w, h)
        .fill(s.low)
        .child(above)
        .child(sea)
        .a11y_hidden()
}

/// Meridian's start page art: today as one thin curve, the sun as the only colour.
fn day_curve(l: &Look, w: f32, h: f32, hour: f32) -> El {
    let y = |hr: f32| h * 0.5 - ((hr - 6.5) / 12.0 * PI).sin() * h * 0.42;
    let pts = |from: f32, to: f32| -> Vec<[f32; 2]> {
        (0..=160)
            .map(|i| from + (to - from) * i as f32 / 160.0)
            .map(|hr| [hr / 24.0 * w, y(hr)])
            .collect()
    };
    let (faint, strong) = (l.ink.alpha(0.16), l.ink.alpha(0.75));
    let mut shape = Shape::new()
        .stroke(pts(hour, 24.0), 1.25, faint)
        .stroke(pts(0.0, hour), 1.25, strong)
        .line([0.0, h * 0.5], [w, h * 0.5], 1.0, LineCap::Butt, l.line);
    for i in 0..=24 {
        let x = i as f32 / 24.0 * w;
        let len = if i % 6 == 0 { 8.0 } else { 4.0 };
        shape = shape.line(
            [x, h * 0.5],
            [x, h * 0.5 + len],
            1.0,
            LineCap::Butt,
            l.ink.alpha(0.3),
        );
    }
    let (sx, sy) = (hour / 24.0 * w, y(hour));
    el().size(w, h)
        .child(canvas(shape).absolute(0.0, 0.0).size(w, h))
        .child(
            el().absolute(sx - 26.0, sy - 26.0)
                .size(52.0, 52.0)
                .radius(26.0)
                .fill(l.page),
        )
        .child(icon(&LOGO, 38.0).absolute(sx - 19.0, sy - 19.0))
        .child(num("06:30", 11.0, 400.0, l.ink3).absolute(w * 6.5 / 24.0 + 8.0, h * 0.5 + 14.0))
        .child(num("18:30", 11.0, 400.0, l.ink3).absolute(w * 18.5 / 24.0 - 40.0, h * 0.5 + 14.0))
        .a11y_hidden()
}

/// Strata's start page art: the mark, enormous and out of focus.
fn soft_sun(w: f32, h: f32, hour: f32, dark: bool) -> El {
    let s = sky(hour, dark);
    let d = h * 0.92;
    let base = if dark { hex(0x141417) } else { hex(0xf4f1ee) };
    let k = if dark { 0.78 } else { 0.9 };
    let (cx, cy) = (w * (0.36 + 0.3 * s.across), h * (0.66 - 0.16 * s.altitude));
    // A half disc is a full circle inside a clip; Rune clamps a radius to half the height.
    let half = |x: f32, y: f32, top: bool, a: Color, b: Color| {
        let r = d / 2.0;
        el().absolute(x - r, y).size(d, r).clip_rounded(0.0).child(
            el().absolute(0.0, if top { 0.0 } else { -r })
                .size(d, d)
                .radius(r)
                .linear_gradient(PI * 0.7, [(0.0, a.alpha(k)), (1.0, b.alpha(k))]),
        )
    };
    el().size(w, h)
        .fill(base)
        .clip_rounded(0.0)
        .child(
            el().absolute(0.0, 0.0)
                .size(w, h)
                .blur(30.0)
                .child(half(cx - d * 0.14, cy - d * 0.54, true, s.sun_a, s.sun_b))
                .child(half(
                    cx + d * 0.14,
                    cy + d * 0.04,
                    false,
                    hex(0xff6a5c),
                    hex(0xff2e93),
                )),
        )
        .a11y_hidden()
}

// ---------------------------------------------------------------- content

const TABS: [(&str, usize, &str); 9] = [
    ("The colour of evening", 0, "almanac.org"),
    ("Release notes 2026.52", 1, "forge.dev"),
    ("Morning edition", 2, "northern.news"),
    ("Field recordings, vol. 4", 4, "tideline.fm"),
    (
        "How twilight works: civil, nautical and astronomical",
        0,
        "almanac.org",
    ),
    ("Rune: layout and springs", 6, "docs.rune.dev"),
    ("Kitchen conversions", 3, "forkful.co"),
    ("Train times Utrecht – Berlin", 5, "metro.rail"),
    ("Kelp forests", 7, "kelp.wiki"),
];

fn article(l: &Look, w: f32, h: f32) -> El {
    let cw = 660.0_f32.min(w - 80.0);
    let x = ((w - cw) / 2.0).round();
    let para = |s: &str| t(s, 16.0, 400.0, l.ink2).w(cw).wrap();
    el().size(w, h).fill(l.page).clip_rounded(0.0).child(
        col()
            .absolute(x, 48.0)
            .w(cw)
            .gap(18.0)
            .child(t("Atmosphere", 13.0, 500.0, l.ink3))
            .child(
                t("The colour of evening", 40.0, 600.0, l.ink)
                    .font(TextStyle::new(40.0, 600.0).tracking(-1.1).lh(44.0)),
            )
            .child(para("When the sun drops towards the horizon its light crosses up to forty times more air than at noon. Blue scatters away first, and what is left is the slow run from gold to rose."))
            .child(
                el().size(cw, 290.0)
                    .radius(8.0)
                    .clip_rounded(8.0)
                    .child(sky_view(cw, 290.0, 18.46, false, 88.0)),
            )
            .child(t("Looking west, eighteen minutes before sunset", 13.0, 400.0, l.ink3))
            .child(para("Twilight comes in three parts. Civil twilight ends when the sun is six degrees below the horizon, and you can still read outside. Nautical twilight ends at twelve degrees.")),
    )
}

fn favourites(l: &Look, ink: Color, glass: bool) -> El {
    let names = ["Almanac", "Forge", "News", "Radio", "Maps", "Recipes"];
    row()
        .gap(if l.dir == Dir::Meridian { 28.0 } else { 14.0 })
        .children(names.iter().enumerate().map(|(i, name)| {
            if l.dir == Dir::Meridian {
                return row()
                    .gap(8.0)
                    .center_y()
                    .child(favicon(i, 14.0))
                    .child(t(*name, 13.0, 500.0, l.ink2));
            }
            let tile = el()
                .size(52.0, 52.0)
                .center()
                .radius(14.0)
                .continuous_corners()
                .hover_scale(1.04);
            let tile = if glass {
                tile.fill(Color::WHITE.alpha(if ink == Color::WHITE { 0.16 } else { 0.42 }))
                    .backdrop_blur(BackdropBlur::new(14.0))
            } else {
                ring(l, tile.fill(l.raised))
            };
            col()
                .w(72.0)
                .gap(8.0)
                .items_center()
                .child(tile.child(favicon(i, 24.0)))
                .child(t(*name, 12.0, 500.0, ink))
        }))
}

fn start(l: &Look, w: f32, h: f32, hour: f32) -> El {
    let clock = format!("{:02}:{:02}", hour as u32, (hour.fract() * 60.0) as u32);
    let root = el().size(w, h).fill(l.page).clip_rounded(0.0);
    match l.dir {
        Dir::Horizon => {
            let night = !sky(hour, l.dark).day;
            let dark_field = l.dark || night;
            // Labels turn dark while the sky behind them is pale, to hold 4.5:1.
            let ink = if !l.dark && (7.2..16.9).contains(&hour) {
                hex(0x17202b)
            } else {
                Color::WHITE
            };
            let (field, text_c) = if dark_field {
                (
                    mix(hex(0x15171f), Color::WHITE, 0.035).alpha(0.66),
                    Color::WHITE.alpha(0.86),
                )
            } else {
                (Color::WHITE.alpha(0.86), hex(0x55555c))
            };
            let note = if (6.5..18.5).contains(&hour) {
                let left = ((18.5 - hour) * 60.0) as u32;
                if left < 60 {
                    format!("Sunset in {left} min")
                } else {
                    format!("Sunset in {} h {:02}", left / 60, left % 60)
                }
            } else {
                "Sunrise at 06:30".to_string()
            };
            let (fw, fy) = (580.0_f32.min(w - 64.0), (h * 0.36).round());
            root.child(sky_view(w, h, hour, l.dark, 132.0).absolute(0.0, 0.0))
                .child(
                    row()
                        .absolute(((w - fw) / 2.0).round(), fy)
                        .size(fw, 54.0)
                        .radius(18.0)
                        .continuous_corners()
                        .fill(field)
                        .backdrop_blur(BackdropBlur::new(24.0).saturate(1.3))
                        .box_shadow(shadow(10.0, 34.0, -8.0, 0.28))
                        .px(18.0)
                        .gap(12.0)
                        .center_y()
                        .child(ico(l, &SEARCH, 18.0, text_c))
                        .child(t("Search or type an address", 16.0, 400.0, text_c)),
                )
                .child(
                    col()
                        .absolute(0.0, fy + 86.0)
                        .w(w)
                        .items_center()
                        .child(favourites(l, ink, true)),
                )
                .child(
                    row()
                        .absolute(28.0, h - 42.0)
                        .w(w - 56.0)
                        .child(num(clock, 13.0, 500.0, Color::WHITE))
                        .child(grow())
                        .child(num(note, 13.0, 500.0, Color::WHITE)),
                )
        }
        Dir::Meridian => {
            let cw = 760.0_f32.min(w - 96.0);
            root.child(
                col()
                    .absolute(
                        ((w - cw) / 2.0).round(),
                        ((h - 590.0) / 2.0).max(24.0).round(),
                    )
                    .w(cw)
                    .child(
                        row()
                            .child(
                                num(clock, 88.0, 400.0, l.ink)
                                    .font(TextStyle::new(88.0, 400.0).tracking(-4.4).lh(92.0)),
                            )
                            .child(grow())
                            .child(
                                col()
                                    .pt(14.0)
                                    .gap(4.0)
                                    .items_end()
                                    .child(t("Tuesday 29 December", 13.0, 500.0, l.ink))
                                    .child(num("12 h 00 of daylight", 13.0, 400.0, l.ink3)),
                            ),
                    )
                    .child(el().h(22.0))
                    .child(day_curve(l, cw, 220.0, hour))
                    .child(el().h(34.0))
                    .child(
                        row()
                            .h(56.0)
                            .w(cw)
                            .gap(14.0)
                            .center_y()
                            .child(t("Search or type an address", 24.0, 400.0, l.ink3))
                            .child(grow())
                            .child(ico(l, &SEARCH, 20.0, l.ink)),
                    )
                    .child(rune::rule(1.5, l.ink).w(cw))
                    .child(el().h(24.0))
                    .child(favourites(l, l.ink2, false)),
            )
        }
        Dir::Strata => {
            let fw = 620.0_f32.min(w - 64.0);
            let y = (h * 0.40).round();
            root.child(soft_sun(w, h, hour, l.dark).absolute(0.0, 0.0))
                .child(
                    row()
                        .absolute(((w - fw) / 2.0).round(), y)
                        .size(fw, 64.0)
                        .radius(32.0)
                        .fill(l.raised.alpha(if l.dark { 0.5 } else { 0.62 }))
                        .backdrop_blur(BackdropBlur::new(30.0).saturate(1.4))
                        .box_shadow(shadow(16.0, 44.0, -12.0, 0.25))
                        .px(24.0)
                        .gap(14.0)
                        .center_y()
                        .child(ico(l, &SEARCH, 20.0, l.ink2))
                        .child(t("Search or type an address", 18.0, 400.0, l.ink2)),
                )
                .child(
                    col()
                        .absolute(0.0, y + 100.0)
                        .w(w)
                        .items_center()
                        .child(favourites(l, l.ink, true)),
                )
        }
    }
}

// ---------------------------------------------------------------- settings

fn toggle(l: &Look, on: bool) -> El {
    let square = l.dir == Dir::Meridian;
    let (w, h, k) = if square {
        (32.0, 18.0, 12.0)
    } else {
        (36.0, 22.0, 18.0)
    };
    let pad = (h - k) / 2.0;
    el().size(w, h)
        .radius(h / 2.0)
        .fill(if on { l.ink } else { l.ink.alpha(0.2) })
        .child(
            el().absolute(if on { w - k - pad } else { pad }, pad)
                .size(k, k)
                .radius(k / 2.0)
                .fill(if on { l.page } else { Color::WHITE })
                .box_shadow(shadow(1.0, 2.0, 0.0, 0.2)),
        )
}

fn segment(l: &Look, names: &[&str], at: usize) -> El {
    if l.dir == Dir::Meridian {
        return row()
            .gap(18.0)
            .children(names.iter().enumerate().map(|(i, n)| {
                col()
                    .gap(5.0)
                    .child(t(
                        *n,
                        13.0,
                        if i == at { 600.0 } else { 400.0 },
                        if i == at { l.ink } else { l.ink3 },
                    ))
                    .child(el().w_full().h(1.5).fill(if i == at {
                        l.ink
                    } else {
                        Color::TRANSPARENT
                    }))
            }));
    }
    row()
        .padding(3.0)
        .radius(10.0)
        .continuous_corners()
        .fill(l.well)
        .children(names.iter().enumerate().map(|(i, n)| {
            let e = row()
                .h(26.0)
                .px(14.0)
                .center_y()
                .radius(7.0)
                .continuous_corners()
                .child(t(*n, 13.0, 500.0, if i == at { l.ink } else { l.ink2 }));
            if i == at {
                e.fill(if l.dark { hex(0x4a4a4d) } else { Color::WHITE })
                    .box_shadow(shadow(1.0, 3.0, 0.0, 0.14))
            } else {
                e
            }
        }))
}

/// A theme card draws a tiny real window in that theme's own colours.
fn theme_card(l: &Look, w: f32, name: &str, dark: bool, storm: bool, on: bool) -> El {
    let m = look(l.dir, dark);
    let (shell, page, bar, accent) = if storm {
        (hex(0x07070a), hex(0x101018), hex(0x2a2a38), hex(0xff2e88))
    } else {
        let shell = if l.dir == Dir::Strata {
            if dark { hex(0x2b2b30) } else { hex(0xdfe0e2) }
        } else {
            m.shell
        };
        (shell, m.page, m.ink.alpha(0.16), m.ink.alpha(0.42))
    };
    let r = if storm { 0.0 } else { 4.0 };
    let bw = w - 16.0;
    let bars = (0..4).map(|i| {
        el().size(34.0 - (i * 5 % 11) as f32, 5.0)
            .radius(if storm { 0.0 } else { 2.5 })
            .fill(if i == 0 { accent } else { bar })
    });
    let mini = el()
        .size(bw, 78.0)
        .radius(if storm { 0.0 } else { 6.0 })
        .clip_rounded(if storm { 0.0 } else { 6.0 })
        .fill(shell)
        .child(
            el().absolute(bw * 0.3, 6.0)
                .size(bw * 0.45, 7.0)
                .radius(if storm { 0.0 } else { 3.5 })
                .fill(bar),
        )
        .child(col().absolute(7.0, 22.0).gap(6.0).children(bars))
        .child(
            el().absolute(50.0, 19.0)
                .size(bw - 55.0, 54.0)
                .radius(r)
                .fill(page),
        );
    let card = col()
        .w(w)
        .padding(8.0)
        .gap(8.0)
        .radius(if l.dir == Dir::Meridian { 6.0 } else { 12.0 })
        .continuous_corners()
        .child(ring(l, mini))
        .child(
            row()
                .px(2.0)
                .child(t(name, 13.0, 500.0, if on { l.ink } else { l.ink2 })),
        );
    if on {
        card.fill(l.well).border(1.5, l.ink)
    } else {
        card
    }
}

fn setting(l: &Look, name: &str, note: &str, control: El) -> El {
    let mut words = col().gap(3.0).child(t(name, 14.0, 500.0, l.ink));
    if !note.is_empty() {
        words = words.child(t(note, 12.5, 400.0, l.ink3));
    }
    row()
        .w_full()
        .py(if l.dir == Dir::Meridian { 16.0 } else { 12.0 })
        .px(if l.dir == Dir::Meridian { 0.0 } else { 16.0 })
        .center_y()
        .child(words)
        .child(grow())
        .child(control)
}

fn settings(l: &Look, w: f32, h: f32) -> El {
    let ruled = l.dir == Dir::Meridian;
    let nav: [(&str, &Icon); 8] = [
        ("Appearance", &STAR),
        ("Start page", &GLOBE),
        ("Tabs and sidebar", &PANEL),
        ("Toolbar", &DOTS),
        ("Search", &SEARCH),
        ("Privacy", &SHIELD),
        ("Shortcuts", &COPY),
        ("About", &INFO),
    ];
    let (nav_w, cw) = (208.0, 600.0_f32.min(w - 208.0 - 96.0));
    let x0 = ((w - nav_w - 40.0 - cw) / 2.0).max(28.0).round();
    let side = col()
        .absolute(x0, 40.0)
        .w(nav_w)
        .gap(2.0)
        .child(
            row()
                .h(34.0)
                .px(if ruled { 0.0 } else { 10.0 })
                .gap(8.0)
                .center_y()
                .radius(10.0)
                .continuous_corners()
                .fill(if ruled { Color::TRANSPARENT } else { l.well })
                .child(ico(l, &SEARCH, 14.0, l.ink3))
                .child(t("Search settings", 13.0, 400.0, l.ink3)),
        )
        .child(if ruled { rule_x(l) } else { el().h(0.0) })
        .child(el().h(10.0))
        .children(nav.iter().enumerate().map(|(i, (n, g))| {
            let on = i == 0;
            let e = row()
                .h(34.0)
                .gap(10.0)
                .center_y()
                .radius(10.0)
                .continuous_corners()
                .hover(if ruled { Color::TRANSPARENT } else { l.hover });
            if ruled {
                return e
                    .child(num(format!("{}", i + 1), 11.0, 400.0, l.ink3).w(16.0))
                    .child(t(
                        *n,
                        14.0,
                        if on { 600.0 } else { 400.0 },
                        if on { l.ink } else { l.ink2 },
                    ));
            }
            let e = e
                .px(10.0)
                .child(ico(l, g, 16.0, if on { l.ink } else { l.ink3 }))
                .child(t(*n, 13.5, 500.0, if on { l.ink } else { l.ink2 }));
            if on { e.fill(l.well) } else { e }
        }));
    let group = |rows: Vec<El>| {
        let last = rows.len() - 1;
        let list = rows.into_iter().enumerate().flat_map(|(i, r)| {
            let line = if i < last {
                Some(
                    row()
                        .px(if ruled { 0.0 } else { 16.0 })
                        .w_full()
                        .child(rule_x(l)),
                )
            } else {
                None
            };
            [Some(r), line].into_iter().flatten()
        });
        let c = col().w(cw).children(list);
        if ruled {
            c
        } else {
            c.radius(14.0).continuous_corners().fill(if l.dark {
                Color::WHITE.alpha(0.045)
            } else {
                hex(0xf5f5f4)
            })
        }
    };
    let tw = ((cw - 24.0) / 3.0).floor();
    let content = col()
        .absolute(x0 + nav_w + 40.0, 36.0)
        .w(cw)
        .child(
            t("Appearance", 26.0, 600.0, l.ink)
                .font(TextStyle::new(if ruled { 34.0 } else { 26.0 }, 600.0).tracking(-0.7)),
        )
        .child(el().h(22.0))
        .child(t("Theme", 13.0, 600.0, l.ink2))
        .child(el().h(10.0))
        .child(
            row()
                .gap(12.0)
                .child(theme_card(l, tw, "Light", false, false, !l.dark))
                .child(theme_card(l, tw, "Dark", true, false, l.dark))
                .child(theme_card(l, tw, "Wavestorm", true, true, false)),
        )
        .child(el().h(22.0))
        .child(group(vec![
            setting(
                l,
                "Follow the system",
                "Switch between light and dark with the desktop",
                toggle(l, true),
            ),
            setting(
                l,
                "Density",
                "",
                segment(l, &["Compact", "Normal", "Roomy"], 1),
            ),
            setting(l, "Motion", "", segment(l, &["Full", "Reduced", "Off"], 0)),
        ]))
        .child(el().h(22.0))
        .child(t("Window", 13.0, 600.0, l.ink2))
        .child(el().h(10.0))
        .child(group(vec![
            setting(
                l,
                "Transparency",
                "The shell only. Pages and text stay solid.",
                segment(
                    l,
                    &["Off", "Subtle", "Strong"],
                    if l.dir == Dir::Strata { 2 } else { 0 },
                ),
            ),
            setting(
                l,
                "Page card",
                "Rounded edge around the page",
                toggle(l, true),
            ),
            setting(l, "Accent", "Links, focus and progress", swatches(l)),
        ]));
    el().size(w, h)
        .fill(l.page)
        .clip_rounded(0.0)
        .child(side)
        .child(content)
}

fn swatches(l: &Look) -> El {
    row().gap(10.0).children(
        [0xf07a4a, 0x3f9fc6, 0x4fae6b, 0xa77be0, 0x8b8b8f]
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let dot = el().size(18.0, 18.0).radius(9.0).fill(hex(*c));
                if i == 0 {
                    dot.outline(1.5, 2.5, l.ink)
                } else {
                    dot
                }
            }),
    )
}

// ---------------------------------------------------------------- chrome

struct Geo {
    bar: f32,
    side: f32,
    gap: f32,
    win_r: f32,
    addr_w: f32,
    addr_h: f32,
}
fn geo(dir: Dir) -> Geo {
    match dir {
        Dir::Horizon => Geo {
            bar: 46.0,
            side: 220.0,
            gap: 6.0,
            win_r: 16.0,
            addr_w: 560.0,
            addr_h: 32.0,
        },
        Dir::Meridian => Geo {
            bar: 40.0,
            side: 208.0,
            gap: 0.0,
            win_r: 8.0,
            addr_w: 560.0,
            addr_h: 40.0,
        },
        Dir::Strata => Geo {
            bar: 56.0,
            side: 236.0,
            gap: 8.0,
            win_r: 22.0,
            addr_w: 540.0,
            addr_h: 38.0,
        },
    }
}

fn address(l: &Look, g: &Geo, s: &State) -> El {
    let url = match s.screen {
        Screen::Start => "",
        Screen::Settings => "Settings",
        _ => "almanac.org",
    };
    let r = if l.dir == Dir::Strata {
        g.addr_h / 2.0
    } else {
        10.0
    };
    let field = row()
        .size(g.addr_w, g.addr_h)
        .radius(r)
        .continuous_corners()
        .px(10.0)
        .center_y();
    let field = match l.dir {
        Dir::Horizon => field.fill(l.well),
        Dir::Meridian => field,
        Dir::Strata => ring(
            l,
            field.fill(l.raised.alpha(if l.dark { 0.45 } else { 0.7 })),
        ),
    };
    if s.screen == Screen::Suggest {
        let field = match l.dir {
            Dir::Horizon => ring(l, field.fill(l.raised)),
            Dir::Meridian => field.border_sides([0.0, 0.0, 1.5, 0.0], l.ink),
            Dir::Strata => field.fill(l.raised),
        };
        // "alm" typed; the rest is the inline completion, shown as a selection.
        return field.gap(10.0).child(ico(l, &SEARCH, 15.0, l.ink2)).child(
            row().center_y().child(t("alm", 14.0, 400.0, l.ink)).child(
                el().h(20.0)
                    .center()
                    .radius(3.0)
                    .fill(l.accent.alpha(if l.dark { 0.3 } else { 0.2 }))
                    .child(t("anac.org", 14.0, 400.0, l.ink)),
            ),
        );
    }
    let lead = match s.screen {
        Screen::Start => &SEARCH,
        Screen::Settings => &GEAR,
        _ => &LOCK,
    };
    let label =
        if l.dir == Dir::Meridian && s.screen != Screen::Start && s.screen != Screen::Settings {
            let full = "almanac.org / atmosphere / the-colour-of-evening";
            rich(full, vec![Span::new(0, 11).weight(600.0).color(l.ink)])
                .font(TextStyle::new(13.0, 400.0))
                .color(l.ink3)
        } else {
            t(
                if url.is_empty() {
                    "Search or type an address"
                } else {
                    url
                },
                13.5,
                if url.is_empty() { 400.0 } else { 500.0 },
                if url.is_empty() { l.ink3 } else { l.ink },
            )
        };
    let page = !matches!(s.screen, Screen::Start | Screen::Settings);
    field
        .child(ico(l, lead, 14.0, l.ink3))
        .child(grow())
        .child(label)
        .child(grow())
        .child(if page {
            ico(l, &STAR, 15.0, l.ink3)
        } else {
            el().size(15.0, 15.0)
        })
}

fn toolbar(l: &Look, g: &Geo, s: &State, w: f32) -> El {
    let (size, r) = match l.dir {
        Dir::Horizon => (32.0, 10.0),
        Dir::Meridian => (30.0, 4.0),
        Dir::Strata => (32.0, 16.0),
    };
    let b = |k: &str, i: &'static Icon, dim: bool| button(l, k, i, size, r, dim);
    let cluster = |items: Vec<El>| {
        let c = row().gap(2.0).center_y().children(items);
        if l.dir == Dir::Strata {
            ring(
                l,
                c.padding(3.0)
                    .radius(19.0)
                    .fill(l.raised.alpha(if l.dark { 0.45 } else { 0.7 })),
            )
        } else {
            c
        }
    };
    let menu_on = s.screen == Screen::Menu;
    let dots = b("Menu", &DOTS, false)
        .fill(if menu_on { l.well } else { Color::TRANSPARENT })
        .on_press(|s: &mut State, _: &mut Tx| {
            s.screen = if s.screen == Screen::Menu {
                Screen::Main
            } else {
                Screen::Menu
            };
        });
    let left = cluster(vec![
        b("Sidebar", &PANEL, false),
        b("Back", &BACK, false),
        b("Forward", &FWD, true),
        b("Reload", &RELOAD, false),
    ]);
    let right = row()
        .gap(if l.dir == Dir::Strata { 8.0 } else { 2.0 })
        .center_y()
        .children([
            cluster(vec![b("Extensions", &PUZZLE, false), dots]),
            cluster(vec![
                b("Minimize", &MIN, false),
                b("Maximize", &MAX, false),
                b("Close", &CLOSE, false),
            ]),
        ]);
    row()
        .absolute(0.0, 0.0)
        .size(w, g.bar)
        .px(if l.dir == Dir::Strata { 10.0 } else { 7.0 })
        .center_y()
        .window_drag()
        .child(left)
        .child(grow())
        .child(right)
        .child(address(l, g, s).absolute(
            ((w - g.addr_w) / 2.0).round(),
            ((g.bar - g.addr_h) / 2.0).round(),
        ))
}

fn sidebar(l: &Look, g: &Geo, s: &State, h: f32) -> El {
    let (row_h, step) = match l.dir {
        Dir::Horizon => (32.0, 2.0),
        Dir::Meridian => (30.0, 0.0),
        Dir::Strata => (36.0, 2.0),
    };
    let first = match s.screen {
        Screen::Start => Some(("New Tab", &SEARCH)),
        Screen::Settings => Some(("Settings", &GEAR)),
        _ => None,
    };
    let mut list = col().w_full().gap(step);
    for (i, (name, fav, _)) in TABS.iter().enumerate() {
        let on = if first.is_some() { i == 3 } else { i == 0 };
        let (name, mark) = match (first, on) {
            (Some((n, g)), true) => (n, ico(l, g, 15.0, l.ink2)),
            _ => (
                *name,
                favicon(*fav, if l.dir == Dir::Strata { 18.0 } else { 16.0 }),
            ),
        };
        let color = if on { l.ink } else { l.ink2 };
        let mut e = row()
            .key(format!("tab{i}"))
            .w_full()
            .h(row_h)
            .px(if l.dir == Dir::Meridian { 14.0 } else { 9.0 })
            .gap(10.0)
            .center_y()
            .radius(if l.dir == Dir::Meridian { 0.0 } else { 9.0 })
            .continuous_corners()
            .hover(l.hover)
            .child(mark)
            .child(
                t(
                    name,
                    13.0,
                    if on && l.dir == Dir::Meridian {
                        600.0
                    } else {
                        500.0
                    },
                    color,
                )
                .grow(1.0)
                .min_w(0.0)
                .truncate_fade(),
            );
        if on {
            e = match l.dir {
                Dir::Horizon => e.fill(l.active).hover(l.active).box_shadow(shadow(
                    1.0,
                    3.0,
                    0.0,
                    if l.dark { 0.0 } else { 0.10 },
                )),
                Dir::Meridian => e.child(
                    el().absolute(5.0, 8.0)
                        .size(2.0, 14.0)
                        .radius(1.0)
                        .fill(l.ink),
                ),
                Dir::Strata => ring(l, e.fill(l.raised.alpha(if l.dark { 0.5 } else { 0.85 }))),
            };
        }
        e = if l.dir == Dir::Meridian {
            e.child(num(format!("{}", i + 1), 11.0, 400.0, l.ink3))
        } else if on {
            e.child(ico(l, &CLOSE, 14.0, l.ink3))
        } else {
            e
        };
        list = list.child(e);
        if i == 1 {
            let pad = if l.dir == Dir::Meridian { 14.0 } else { 9.0 };
            list = list.child(row().w_full().px(pad).py(6.0).child(rule_x(l)));
        }
    }
    list = list.child(
        row()
            .h(row_h)
            .px(if l.dir == Dir::Meridian { 14.0 } else { 9.0 })
            .gap(10.0)
            .center_y()
            .radius(9.0)
            .hover(l.hover)
            .child(ico(l, &PLUS, 16.0, l.ink3))
            .child(t("New Tab", 13.0, 500.0, l.ink3)),
    );
    match l.dir {
        Dir::Horizon => list.absolute(6.0, g.bar).w(g.side - 12.0),
        Dir::Meridian => list.absolute(0.0, g.bar + 8.0).w(g.side),
        Dir::Strata => ring(
            l,
            el().absolute(g.gap, g.bar)
                .size(g.side - g.gap * 2.0, h - g.bar - g.gap)
                .radius(14.0)
                .continuous_corners()
                .fill(l.raised.alpha(if l.dark { 0.28 } else { 0.42 }))
                .padding(6.0)
                .child(list),
        ),
    }
}

fn suggestions(l: &Look, g: &Geo, w: f32) -> El {
    let data: [(&Icon, &str, &str, &str, usize); 6] = [
        (
            &GLOBE,
            "The colour of evening",
            "almanac.org",
            "Switch to tab",
            0,
        ),
        (
            &STAR,
            "Almanac: sun and moon times",
            "almanac.org/today",
            "",
            0,
        ),
        (
            &CLOCK,
            "Almond flour, by weight",
            "forkful.co/convert",
            "",
            3,
        ),
        (&CLOCK, "How twilight works", "almanac.org/twilight", "", 0),
        (&SEARCH, "almanac", "Search DuckDuckGo", "", 9),
        (&SEARCH, "almanac 2027", "", "", 9),
    ];
    let pad = if l.dir == Dir::Meridian { 0.0 } else { 6.0 };
    let r = match l.dir {
        Dir::Horizon => 14.0,
        Dir::Meridian => 6.0,
        Dir::Strata => 20.0,
    };
    let list = col()
        .w(g.addr_w)
        .padding(pad)
        .children(data.iter().enumerate().map(|(i, (g_, a, b, tag, fav))| {
            let on = i == 0;
            let mark = if *fav < 9 && i < 4 {
                favicon(*fav, 16.0)
            } else {
                ico(l, g_, 15.0, l.ink3)
            };
            let mut e = row()
                .w_full()
                .h(38.0)
                .px(if l.dir == Dir::Meridian { 12.0 } else { 10.0 })
                .gap(12.0)
                .center_y()
                .radius(r - pad)
                .continuous_corners()
                .fill(if on { l.well } else { Color::TRANSPARENT })
                .hover(l.hover)
                .child(mark)
                .child(t(*a, 13.5, 500.0, l.ink))
                .child(t(*b, 13.0, 400.0, l.ink3))
                .child(grow());
            if !tag.is_empty() {
                e = e.child(t(*tag, 12.0, 500.0, l.accent));
            } else if i == 1 || i == 2 {
                e = e.child(ico(l, g_, 13.0, l.ink3));
            }
            e
        }));
    popover(l, list, r).absolute(
        ((w - g.addr_w) / 2.0).round(),
        if l.dir == Dir::Meridian {
            g.bar + 1.0
        } else {
            (g.bar + g.addr_h) / 2.0 + 6.0
        },
    )
}

fn menu(l: &Look, g: &Geo, w: f32) -> El {
    let rows: [(&str, &str, &Icon); 13] = [
        ("New tab", "Ctrl+T", &PLUS),
        ("New window", "Ctrl+N", &COPY),
        ("New private window", "Ctrl+Shift+N", &SHIELD),
        ("", "", &PLUS),
        ("Bookmarks", "Ctrl+Shift+O", &STAR),
        ("History", "Ctrl+H", &CLOCK),
        ("Extensions", "", &PUZZLE),
        ("", "", &PLUS),
        ("Zoom", "", &SEARCH),
        ("Find in page", "Ctrl+F", &SEARCH),
        ("Settings", "Ctrl+,", &GEAR),
        ("", "", &PLUS),
        ("Quit", "Ctrl+Q", &CLOSE),
    ];
    let r = match l.dir {
        Dir::Horizon => 14.0,
        Dir::Meridian => 6.0,
        Dir::Strata => 18.0,
    };
    let list = col()
        .w(288.0)
        .padding(6.0)
        .children(rows.iter().enumerate().map(|(i, (a, k, g_))| {
            if a.is_empty() {
                return row().w_full().px(10.0).py(6.0).child(rule_x(l));
            }
            let e = row()
                .w_full()
                .h(32.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(r - 6.0)
                .continuous_corners()
                .fill(if i == 4 { l.well } else { Color::TRANSPARENT })
                .hover(l.well);
            let e = if l.dir == Dir::Meridian {
                e
            } else {
                e.child(ico(l, g_, 16.0, l.ink2))
            };
            let e = e.child(t(*a, 13.0, 500.0, l.ink)).child(grow());
            if *a == "Zoom" {
                e.child(ico(l, &MIN, 14.0, l.ink2))
                    .child(num("100%", 12.5, 500.0, l.ink))
                    .child(ico(l, &PLUS, 14.0, l.ink2))
            } else {
                e.child(num(*k, 12.0, 400.0, l.ink3))
            }
        }));
    popover(l, list, r)
        .key("menu")
        .origin(0.6, 0.0)
        .transition(rune::Transition::scale(0.96).combined(rune::Transition::opacity()))
        .absolute(
            w - 288.0 - if l.dir == Dir::Strata { 74.0 } else { 62.0 },
            g.bar - 1.0,
        )
}

fn wallpaper(w: f32, h: f32, dark: bool) -> El {
    let p = |l: u32, d: u32| hex(if dark { d } else { l });
    let blob = |x: f32, y: f32, r: f32, c: Color| {
        el().absolute(x - r, y - r)
            .size(r * 2.0, r * 2.0)
            .radial_gradient([0.5, 0.5], r, [(0.0, c.alpha(0.9)), (1.0, c.alpha(0.0))])
    };
    el().absolute(0.0, 0.0)
        .size(w, h)
        .clip_rounded(0.0)
        .fill(p(0xc9d3d8, 0x1b2430))
        .child(blob(w * 0.1, h * 0.2, w * 0.5, p(0xe7c9b0, 0x3d3a55)))
        .child(blob(w * 0.9, h * 0.1, w * 0.45, p(0xa9c0cf, 0x1d3a4d)))
        .child(blob(w * 0.75, h * 0.95, w * 0.5, p(0xb9c4a8, 0x3f2f3f)))
        .child(blob(w * 0.05, h * 1.0, w * 0.4, p(0xd99f8c, 0x59384a)))
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (fw, fh) = cx.window_size();
    let l = look(s.dir, s.dark);
    let g = geo(s.dir);
    let m = if s.bare { 0.0 } else { 40.0 };
    let (w, h) = (fw - m * 2.0, fh - m * 2.0);
    let (px, py) = (g.side, g.bar);
    let (pw, ph) = match s.dir {
        Dir::Meridian => (w - px, h - py),
        _ => (w - px - g.gap, h - py - g.gap),
    };
    let body = match s.screen {
        Screen::Start => start(&l, pw, ph, s.hour),
        Screen::Settings => settings(&l, pw, ph),
        _ => article(&l, pw, ph),
    };
    let inner = (g.win_r - g.gap).max(0.0);
    let page = el().absolute(px, py).size(pw, ph).fill(l.page);
    let page = match s.dir {
        Dir::Meridian => page
            .corners([8.0, 0.0, 8.0, 0.0])
            .clip_corners([8.0, 0.0, 8.0, 0.0])
            .child(body)
            .child(
                el().absolute(0.0, 0.0)
                    .size(pw, ph)
                    .corners([8.0, 0.0, 8.0, 0.0])
                    .border_sides([1.0, 0.0, 0.0, 1.0], l.line),
            ),
        _ => page
            .radius(inner)
            .continuous_corners()
            .box_shadow(shadow(1.0, 4.0, 0.0, if s.dark { 0.3 } else { 0.10 }))
            .child(
                el().size(pw, ph)
                    .radius(inner)
                    .continuous_corners()
                    .clip_rounded(inner)
                    .child(body),
            ),
    };
    let mut win = el()
        .absolute(m, m)
        .size(w, h)
        .radius(g.win_r)
        .continuous_corners()
        .fill(l.shell)
        .child(toolbar(&l, &g, s, w))
        .child(sidebar(&l, &g, s, h))
        .child(page);
    if s.dir == Dir::Strata {
        win = win.backdrop_blur(BackdropBlur::new(48.0).saturate(1.5));
    }
    win = ring(&l, win).box_shadow(shadow(24.0, 60.0, -10.0, if s.dark { 0.6 } else { 0.32 }));
    if s.screen == Screen::Suggest {
        win = win.child(suggestions(&l, &g, w));
    }
    if s.screen == Screen::Menu {
        win = win.child(menu(&l, &g, w));
    }
    el().size(fw, fh)
        .child(wallpaper(fw, fh, s.dark))
        .child(win)
}

fn main() {
    let mut spec = AppSpec::new("Solene directions", (1360.0, 880.0), init, view);
    spec.on_key = Some(on_key);
    rune::run(spec);
}
