//! Solene takes the colors of the site in front, when you ask for it.
//!
//! A script beside the page reports what it paints at the top, its
//! `theme-color` and the colors of its buttons. [`dress`] makes a theme of
//! that, which always stays readable: the site picks a hue and how light the
//! window is, never the contrast of a label.

use std::collections::{HashMap, VecDeque};

use rune::{Color, Tx};
use solene_core::ViewId;
use solene_engine::{EngineCommand, EngineEvent};
use solene_store::sites::SITE_COLORS;

use crate::parts::tools;
use crate::state::{State, host_of_url, is_http_or_https};
use crate::theme::{ThemeTokens, blend, contrast, faint, family, mix_tokens, suits, with_colors};

const LOOK: &str = include_str!("colors.js");
/// Seconds from one theme to the next.
const FADE: f64 = 0.24;
/// Pages that change all the time are not asked more often than this.
const REST: f64 = 0.25;
/// The times between looks at a page that is new. Styles and scripts come late.
const LOOKS: [f64; 6] = [0.3, 0.3, 0.4, 0.7, 1.2, 2.0];
/// A button that switches the page to dark needs a moment, and so does a bar
/// that changes as the page scrolls.
const AFTER_INPUT: f64 = 0.4;
const SITES_KEPT: usize = 200;
/// The page in this many pixels across, to see what a picture at the top shows.
const ACROSS: u32 = 64;

/// The colors of one site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    /// The `theme-color` it asks for.
    theme: Option<Color>,
    /// What it paints next to the toolbar.
    top: Option<Color>,
    /// Its ground.
    page: Color,
    accent: Option<Color>,
}

/// Where the color of the window comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum From {
    Auto,
    Page,
    Brand,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Strength {
    /// The theme with a hint of the site, from 0 to 1.
    Subtle(f32),
    /// The window continues the page. `keep` leaves a dark theme dark and a
    /// light one light.
    Full { keep: bool },
}

/// What to make of a site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Style {
    strength: Strength,
    from: From,
    accent: bool,
}

type Dress = Option<(Look, Style)>;

#[derive(Default)]
pub(super) struct Colors {
    looks: HashMap<ViewId, Look>,
    /// By host, so that a site you know has its colors at once.
    sites: HashMap<String, Look>,
    /// Hosts in the order they came.
    order: VecDeque<String>,
    /// Look at these pages as soon as they are in front. `true` for a new page,
    /// which gets all of [`LOOKS`].
    due: HashMap<ViewId, bool>,
    /// And at this one again, at this time, with the looks it had.
    again: Option<(ViewId, f64, usize)>,
    /// This page turned from dark to light, or back, in the last look. One
    /// look is not enough to follow it, or a page that starts white flashes.
    doubt: Option<(ViewId, bool)>,
    /// Input landed in this page.
    touched: Option<ViewId>,
    asked_at: Option<f64>,
    /// Whether the theme itself is dark. Sites may answer with other colors.
    own_dark: Option<bool>,
    old: Dress,
    now: Dress,
    /// When the change from `old` to `now` began, and how far it is.
    fade: Option<(f64, f32)>,
}

/// See `colors.js`.
type Report = (u8, bool, Option<u32>, Option<u32>, u32, Vec<(u32, f32)>);
const DONE: u8 = 2;

impl Colors {
    fn remember(&mut self, host: String, look: Look) {
        if self.sites.insert(host.clone(), look).is_none() {
            self.order.push_back(host);
        }
        while self.order.len() > SITES_KEPT
            && let Some(oldest) = self.order.pop_front()
        {
            self.sites.remove(&oldest);
        }
    }

    /// The colors tell where someone was, so they go with the history.
    pub(super) fn forget(&mut self) {
        self.sites.clear();
        self.order.clear();
    }

    pub(super) fn touched(&mut self, view: ViewId) {
        self.touched = Some(view);
    }

    /// Take over what a page shows, once that is certain. Says if it did.
    fn offer(&mut self, view: ViewId, look: Look, stage: u8, plain: bool) -> bool {
        // White because nothing else came yet.
        if plain && stage < DONE {
            return false;
        }
        let dark = is_dark(look.ground(From::Auto));
        let shown = self.looks.get(&view);
        let shown = shown.map_or(self.own_dark.unwrap_or(dark), |look| {
            is_dark(look.ground(From::Auto))
        });
        if dark != shown && self.doubt != Some((view, dark)) {
            self.doubt = Some((view, dark));
            // The last look needs one more to be sure.
            if let Some((of, _, had)) = &mut self.again
                && *of == view
            {
                *had = (*had).min(LOOKS.len() - 1);
            }
            return false;
        }
        self.doubt = None;
        self.looks.insert(view, look);
        true
    }
}

fn is_dark(color: Color) -> bool {
    color.to_oklab()[0] < 0.6
}

fn is_on(s: &State) -> bool {
    s.config.text("appearance.site_colors") != "off"
}

/// Whether this site may lend its colors.
pub(crate) fn lends(s: &State, url: &str) -> bool {
    s.store.sites().get(url, &SITE_COLORS) != Some(false)
}

/// Whether the switch for one site has anything to switch.
pub(crate) fn offered(s: &State) -> bool {
    is_on(s)
}

pub(crate) fn lend(s: &mut State, url: &str, on: bool) {
    let own = (!on).then_some(false);
    s.store.sites().set(url, &SITE_COLORS, own);
}

pub(super) fn event(s: &mut State, event: &EngineEvent) {
    let colors = &mut s.parts.page.colors;
    match event {
        EngineEvent::LoadStarted { view_id, url } => {
            // Until the page tells, a known site has the colors of last time
            // and any other keeps what is there, so nothing flashes.
            if let Some(look) = colors.sites.get(&host_of_url(url)).copied() {
                colors.looks.insert(*view_id, look);
            }
            colors.doubt = None;
            colors.due.insert(*view_id, true);
        }
        EngineEvent::UrlChanged { view_id, .. } | EngineEvent::LoadFinished { view_id, .. } => {
            colors.due.insert(*view_id, true);
        }
        // Some pages change these all the time.
        EngineEvent::TitleChanged { view_id, .. }
        | EngineEvent::ThemeColorChanged { view_id, .. }
        | EngineEvent::FaviconChanged { view_id, .. } => {
            colors.due.entry(*view_id).or_insert(false);
        }
        EngineEvent::LoadFailed { view_id, .. }
        | EngineEvent::Crashed { view_id, .. }
        | EngineEvent::ViewClosed { view_id } => {
            colors.looks.remove(view_id);
            colors.due.remove(view_id);
        }
        _ => {}
    }
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let own_dark = s.parts.privacy.is_dark();
    let colors = &mut s.parts.page.colors;
    if colors.own_dark != own_dark {
        // Sites hear of it, and many have colors for both.
        if colors.own_dark.is_some() {
            colors.forget();
            colors
                .due
                .extend(colors.looks.keys().map(|view| (*view, true)));
        }
        colors.own_dark = own_dark;
    }
    if is_on(s) {
        ask(s, t, tx);
    }
    let wanted = wanted(s);
    let off = s.motion() == crate::theme::Motion::Off;
    let colors = &mut s.parts.page.colors;
    let mut changed = false;
    if let Some((start, k)) = &mut colors.fade {
        *k = (((t - *start) / FADE) as f32).clamp(0.0, 1.0);
        changed = true;
        if *k >= 1.0 {
            colors.fade = None;
        }
    }
    // A change during a fade waits until it is done, which is soon.
    if colors.fade.is_none() && colors.now != wanted {
        colors.old = std::mem::replace(&mut colors.now, wanted);
        colors.fade = (!off).then_some((t, 0.0));
        changed = true;
    }
    if colors.fade.is_some() {
        tx.wake_after(std::time::Duration::from_millis(16));
    }
    changed
}

fn style(s: &State) -> Option<Style> {
    let strength = match s.config.text("appearance.site_colors").as_str() {
        "subtle" => Strength::Subtle(s.config.int("appearance.site_colors_amount") as f32 / 100.0),
        "full" => Strength::Full {
            keep: s.config.on("appearance.site_colors_keep"),
        },
        _ => return None,
    };
    let from = match s.config.text("appearance.site_colors_from").as_str() {
        "page" => From::Page,
        "brand" => From::Brand,
        _ => From::Auto,
    };
    Some(Style {
        strength,
        from,
        accent: s.config.on("appearance.site_colors_accent"),
    })
}

/// What the window should look like: the colors of the page in front.
fn wanted(s: &State) -> Dress {
    let style = style(s)?;
    let tab = s.browser.active_tab()?;
    if !is_http_or_https(&tab.url) || !lends(s, &tab.url) || tools::reader_is_open(s) {
        return None;
    }
    let look = *s.parts.page.colors.looks.get(&s.active_view()?)?;
    Some((look, style))
}

fn ask(s: &mut State, t: f64, tx: &mut Tx) {
    let Some(view) = s.active_view() else { return };
    let Some(tab) = s.browser.active_tab() else {
        return;
    };
    if !is_http_or_https(&tab.url) || !s.window_visible {
        return;
    }
    let url = tab.url.clone();
    let colors = &mut s.parts.page.colors;
    // Another page in front starts anew when it has something to tell.
    colors.again = colors.again.filter(|(of, ..)| *of == view);
    if colors.touched.take() == Some(view) && colors.again.is_none() {
        colors.again = Some((view, t + AFTER_INPUT, LOOKS.len() - 1));
    }
    let due = colors.due.get(&view).copied();
    let late = colors.again.filter(|(_, at, _)| t + 0.001 >= *at);
    if due.is_none() && late.is_none() {
        if let Some((_, at, _)) = colors.again {
            wake(tx, at - t);
        }
        return;
    }
    if let Some(asked) = colors.asked_at
        && t < asked + REST
    {
        return wake(tx, asked + REST - t);
    }
    colors.asked_at = Some(t);
    colors.due.remove(&view);
    let had = match (due, colors.again) {
        (Some(true), _) => 0,
        (_, Some((.., had))) => had,
        _ => LOOKS.len() - 1,
    };
    colors.again = LOOKS.get(had).map(|wait| (view, t + wait, had + 1));
    if let Some(wait) = LOOKS.get(had) {
        wake(tx, *wait);
    }
    s.query(
        |request_id| EngineCommand::RunScript {
            request_id,
            view_id: view,
            source: LOOK.into(),
        },
        move |s, event| {
            let EngineEvent::ScriptResult {
                json: Some(json), ..
            } = event
            else {
                return;
            };
            let Ok(Some(report)) = serde_json::from_str::<Option<Report>>(&json) else {
                return;
            };
            // A picture has no color to ask for, and a darkened page doesn't
            // know what became of its colors. The pixels tell.
            if report.3.is_none() || tools::darkens(s, &url) {
                look_at_pixels(s, view, url, report);
            } else {
                take(s, view, &url, &report);
            }
        },
    );
}

fn look_at_pixels(s: &mut State, view: ViewId, url: String, mut report: Report) {
    s.query(
        |request_id| EngineCommand::Thumbnail {
            request_id,
            view_id: view,
            width: ACROSS,
            height: ACROSS,
        },
        move |s, event| {
            if let EngineEvent::ThumbnailReady { rgba, .. } = event
                && let Some(top) = most_seen(rgba.get(..ACROSS as usize * 4).unwrap_or_default())
            {
                report.3 = Some(top);
                if tools::darkens(s, &url) {
                    (report.2, report.4) = (None, top);
                }
            }
            take(s, view, &url, &report);
        },
    );
}

fn take(s: &mut State, view: ViewId, url: &str, report: &Report) {
    // You went somewhere else in the meantime.
    if !s.view_url(view).is_some_and(|now| same_site(now, url)) {
        return;
    }
    let icon = s.page(view).and_then(|page| page.icon_color);
    let look = look_of(report, icon);
    let keep = report.0 == DONE && !s.private_window;
    let colors = &mut s.parts.page.colors;
    if colors.offer(view, look, report.0, report.1) && keep {
        colors.remember(host_of_url(url), look);
    }
}

fn wake(tx: &mut Tx, seconds: f64) {
    tx.wake_after(std::time::Duration::from_secs_f64(seconds.max(0.0)));
}

fn same_site(a: &str, b: &str) -> bool {
    host_of_url(a) == host_of_url(b)
}

/// The color that covers most of these pixels.
fn most_seen(rgba: &[u8]) -> Option<u32> {
    let mut buckets: HashMap<[u8; 3], (u32, [u32; 3])> = HashMap::new();
    for pixel in rgba.as_chunks::<4>().0 {
        let rgb = [pixel[0], pixel[1], pixel[2]];
        let bucket = buckets.entry(rgb.map(|part| part >> 5)).or_default();
        bucket.0 += 1;
        for (sum, part) in bucket.1.iter_mut().zip(rgb) {
            *sum += u32::from(part);
        }
    }
    let (count, sums) = buckets.into_values().max()?;
    let [r, g, b] = sums.map(|sum| sum / count);
    Some(r << 16 | g << 8 | b)
}

/// How colorful, from 0 for gray to about 0.3.
fn chroma(color: Color) -> f32 {
    let [_, a, b, _] = color.to_oklab();
    a.hypot(b)
}

/// Enough color to call it one.
const COLORFUL: f32 = 0.055;

impl Look {
    /// The color that the window takes.
    fn ground(&self, from: From) -> Color {
        // `theme-color` is what the site wants to have around it. Many sites leave
        // an old black or white there, though, and then what you see counts.
        let auto = || match (self.theme, self.top) {
            (Some(theme), Some(top)) if chroma(theme) < COLORFUL && !alike(theme, top) => top,
            (Some(theme), _) => theme,
            (None, Some(top)) => top,
            (None, None) => self.page,
        };
        match from {
            From::Auto => auto(),
            From::Page => self.top.unwrap_or(self.page),
            From::Brand => self
                .theme
                .filter(|color| chroma(*color) >= COLORFUL)
                .or(self.accent)
                .unwrap_or_else(auto),
        }
    }
}

fn look_of((_, _, theme, top, page, marks): &Report, icon: Option<u32>) -> Look {
    let theme = theme.map(Color::srgb);
    let top = top.map(Color::srgb);
    // Buttons count by their size, text a little. The icon is the last word on
    // a site without colors of its own.
    let mut all: Vec<(Color, f32)> = marks
        .iter()
        .map(|(color, weight)| (Color::srgb(*color), weight.clamp(0.0, 30.0)))
        .collect();
    all.extend(theme.map(|color| (color, 8.0)));
    all.extend(top.map(|color| (color, 4.0)));
    all.extend(icon.map(|color| (Color::srgb(color), 6.0)));
    let weight_near = |color: Color| -> f32 {
        let near = all.iter().filter(|(other, _)| alike(color, *other));
        near.map(|(_, weight)| weight).sum()
    };
    // Shades of one color help each other, and then the most used one stands
    // for all of them.
    let strongest = all
        .iter()
        .filter(|(color, _)| {
            chroma(*color) >= COLORFUL && (0.2..=0.97).contains(&color.to_oklab()[0])
        })
        .map(|(color, _)| (*color, weight_near(*color) * chroma(*color).min(0.16)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    let accent = strongest.and_then(|(color, _)| {
        all.iter()
            .filter(|(other, _)| alike(color, *other) && chroma(*other) >= COLORFUL)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(color, _)| *color)
    });
    Look {
        theme,
        top,
        page: Color::srgb(*page),
        accent,
    }
}

/// Whether two colors look like the same one, light differences aside.
fn alike(a: Color, b: Color) -> bool {
    let (a, b) = (a.to_oklab(), b.to_oklab());
    (a[1] - b[1]).hypot(a[2] - b[2]) < 0.06 && (a[0] - b[0]).abs() < 0.25
}

/// The color that stands out most in a picture, for a site's icon.
pub(crate) fn vivid(rgba: &[u8]) -> Option<u32> {
    // Buckets of sixteen steps each: weight, and the sums of the channels.
    let mut buckets: HashMap<[u8; 3], (f32, [f32; 3])> = HashMap::new();
    for pixel in rgba.as_chunks::<4>().0.iter().step_by(3) {
        if pixel[3] < 200 {
            continue;
        }
        let rgb = [pixel[0], pixel[1], pixel[2]];
        let (high, low) = (rgb.iter().max()?, rgb.iter().min()?);
        let spread = f32::from(high - low);
        if spread < 40.0 || *high < 50 {
            continue;
        }
        let bucket = buckets.entry(rgb.map(|part| part >> 4)).or_default();
        bucket.0 += spread;
        for (sum, part) in bucket.1.iter_mut().zip(rgb) {
            *sum += f32::from(part) * spread;
        }
    }
    let (weight, sums) = buckets.into_values().max_by(|a, b| {
        // Equal weights fall the same way each time.
        a.0.total_cmp(&b.0).then(a.1[0].total_cmp(&b.1[0]))
    })?;
    let [r, g, b] = sums.map(|sum| (sum / weight).round() as u32);
    Some(r << 16 | g << 8 | b)
}

/// The theme in the colors of the page in front, halfway while it changes.
pub(crate) fn apply(s: &State, t: ThemeTokens) -> ThemeTokens {
    let colors = &s.parts.page.colors;
    match colors.fade {
        Some((_, k)) => {
            let k = k * k * (3.0 - 2.0 * k);
            mix_tokens(&dress(&t, colors.old), dress(&t, colors.now), k)
        }
        None => dress(&t, colors.now),
    }
}

fn dress(base: &ThemeTokens, dress: Dress) -> ThemeTokens {
    let Some((look, style)) = dress else {
        return base.clone();
    };
    let color = look.ground(style.from);
    let hue = Some(color)
        .filter(|color| chroma(*color) >= COLORFUL)
        .or(look.accent);
    let (mut t, ground) = match style.strength {
        Strength::Full { keep } => {
            let ground = readable(color);
            let fits = suits(ground, base.dark);
            if keep && !fits {
                (base.clone(), hinted(base.window_bg, hue, 0.03))
            } else {
                // Menus and dialogs go along with the window.
                (family(base, fits == base.dark), ground)
            }
        }
        Strength::Subtle(amount) => (base.clone(), hinted(base.window_bg, hue, 0.045 * amount)),
    };
    let mut set = vec![("window_bg", ground)];
    if let Some(accent) = look.accent.filter(|_| style.accent) {
        // The accent marks things on a page of Solene's own.
        t.accent = accent;
        let better = faint(&t).into_iter().find(|one| one.field == "accent");
        set.push(("accent", better.map_or(accent, |one| one.better)));
    }
    let mut t = with_colors(t, &set);
    // White can't be lifted, so the tab in front is a shade darker there.
    let tab = blend(t.tab_active_bg, t.sidebar_bg);
    if contrast(tab, t.sidebar_bg) < 1.06 {
        let ink = if suits(ground, true) {
            Color::WHITE
        } else {
            Color::BLACK
        };
        t.tab_active_bg = blend(ink.alpha(0.08), t.sidebar_bg);
    }
    t
}

/// This color, moved out of the middle where no label reads well.
fn readable(ground: Color) -> Color {
    let ink = if contrast(Color::WHITE, ground) >= contrast(Color::BLACK, ground) * 0.6 {
        Color::WHITE
    } else {
        Color::BLACK
    };
    let [light, a, b, _] = ground.to_oklab();
    let step = if ink == Color::WHITE { -0.01 } else { 0.01 };
    (0..60)
        .map(|n| Color::from_oklab_mapped([(light + step * n as f32).clamp(0.0, 1.0), a, b, 1.0]))
        .find(|color| contrast(ink, *color) >= 6.5)
        .unwrap_or(ground)
}

/// The theme's own ground with a little of `hue`, `most` at the strongest.
fn hinted(ground: Color, hue: Option<Color>, most: f32) -> Color {
    let Some(hue) = hue else { return ground };
    let [light, ..] = ground.to_oklab();
    let [_, a, b, _] = hue.to_oklab();
    let strong = a.hypot(b).max(0.001);
    let much = strong.min(most) / strong;
    Color::from_oklab_mapped([light, a * much, b * much, 1.0]).alpha(ground.a)
}

impl Look {
    fn plain(ground: u32, accent: Option<u32>) -> Self {
        Self {
            theme: None,
            top: None,
            page: Color::srgb(ground),
            accent: accent.map(Color::srgb),
        }
    }
}

/// For scenes and tests: the page in front has these colors, without a fade.
pub(crate) fn show_now(s: &mut State, strength: &str, ground: u32, accent: Option<u32>) {
    let value = solene_core::Value::Text(strength.to_string());
    let _ = s.config.set("appearance.site_colors", value);
    if let Some(view) = s.active_view() {
        let look = Look::plain(ground, accent);
        s.parts.page.colors.looks.insert(view, look);
        s.parts.page.colors.now = wanted(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeTokens;

    fn dressed(
        base: &ThemeTokens,
        strength: Strength,
        ground: u32,
        accent: Option<u32>,
    ) -> ThemeTokens {
        dress(base, Some((Look::plain(ground, accent), styled(strength))))
    }

    fn styled(strength: Strength) -> Style {
        Style {
            strength,
            from: From::Auto,
            accent: true,
        }
    }

    const FULL: Strength = Strength::Full { keep: false };
    const KEEP: Strength = Strength::Full { keep: true };

    #[test]
    fn every_site_leaves_a_theme_that_reads_well() {
        let steps = [0x00, 0x40, 0x80, 0xc0, 0xff];
        for base in [ThemeTokens::neutral_light(), ThemeTokens::neutral_dark()] {
            for strength in [Strength::Subtle(0.5), Strength::Subtle(1.0), FULL, KEEP] {
                for rgb in 0..125 {
                    let ground = steps[rgb / 25] << 16 | steps[rgb / 5 % 5] << 8 | steps[rgb % 5];
                    for accent in [None, Some(ground), Some(0xffee00), Some(0x0000c0)] {
                        let t = dressed(&base, strength, ground, accent);
                        let bad = faint(&t);
                        assert!(
                            bad.is_empty(),
                            "{strength:?} {ground:06x} {accent:x?}: {bad:?}"
                        );
                        let tab = blend(t.tab_active_bg, t.sidebar_bg);
                        let seen = contrast(tab, t.sidebar_bg);
                        assert!(
                            seen >= 1.05,
                            "{strength:?} {ground:06x}: no tab in front, {seen}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_dark_site_brings_the_dark_theme_along() {
        let light = ThemeTokens::neutral_light();
        assert!(dressed(&light, FULL, 0x0d1117, None).dark);
        assert!(!dressed(&light, FULL, 0xffffff, None).dark);
        assert!(!dressed(&light, Strength::Subtle(0.5), 0x0d1117, None).dark);
        assert!(!dressed(&light, KEEP, 0x0d1117, None).dark);
        let dark = ThemeTokens::neutral_dark();
        assert!(dressed(&dark, KEEP, 0xffffff, None).dark);
        let own = dress(&light, None);
        assert_eq!(own, light);
    }

    #[test]
    fn the_page_decides_over_an_old_theme_color() {
        // White was left in the head of a page with a dark top.
        let marks = vec![
            (0x1a73e8, 3.0),
            (0x202124, 9.0),
            (0x1b6fe0, 1.0),
            (0xd93025, 2.0),
        ];
        let look = look_of(
            &(DONE, false, Some(0xffffff), Some(0x101418), 0xffffff, marks),
            None,
        );
        assert_eq!(look.ground(From::Auto), Color::srgb(0x101418));
        // Blue wins with two shades, and gray is no accent.
        assert_eq!(look.accent, Some(Color::srgb(0x1a73e8)));
        let look = look_of(
            &(
                DONE,
                false,
                Some(0xe50914),
                Some(0x000000),
                0x000000,
                vec![],
            ),
            None,
        );
        assert_eq!(look.ground(From::Auto), Color::srgb(0xe50914));
        let look = look_of(&(DONE, false, None, None, 0xfafafa, vec![]), Some(0x00aa55));
        assert_eq!(look.ground(From::Auto), Color::srgb(0xfafafa));
        assert_eq!(look.accent, Some(Color::srgb(0x00aa55)));
    }

    #[test]
    fn you_choose_where_the_color_comes_from() {
        let marks = vec![(0x1a73e8, 9.0)];
        let look = look_of(&(DONE, false, None, Some(0x202020), 0xffffff, marks), None);
        assert_eq!(look.ground(From::Page), Color::srgb(0x202020));
        assert_eq!(look.ground(From::Brand), Color::srgb(0x1a73e8));
    }

    #[test]
    fn a_page_that_starts_white_does_not_flash() {
        let view = ViewId::new(1);
        let white = Look::plain(0xffffff, None);
        let dark = Look::plain(0x0d1117, None);
        let mut colors = Colors {
            own_dark: Some(true),
            ..Colors::default()
        };
        // No styles yet, then white until a script makes it dark.
        for _ in 0..3 {
            assert!(!colors.offer(view, white, 1, true));
        }
        assert!(!colors.offer(view, white, 1, false));
        assert!(colors.offer(view, dark, 1, false));
        // One white moment of a dark page changes nothing either.
        assert!(!colors.offer(view, white, DONE, true));
        assert!(colors.offer(view, dark, DONE, false));
        assert_eq!(colors.looks[&view], dark);
        // A page that stays white is white.
        assert!(!colors.offer(view, white, DONE, true));
        assert!(colors.offer(view, white, DONE, true));
    }

    #[test]
    fn the_pixels_tell_what_a_picture_shows() {
        let mut row = [20, 40, 60, 255].repeat(40);
        row.extend([250, 250, 250, 255].repeat(24));
        assert_eq!(most_seen(&row), Some(0x14283c));
        assert_eq!(most_seen(&[]), None);
    }

    #[test]
    fn an_icon_has_the_color_that_stands_out() {
        let pixels = |color: [u8; 4], count: usize| color.repeat(count);
        let mut icon = pixels([255, 255, 255, 255], 300);
        icon.extend(pixels([200, 30, 40, 255], 90));
        icon.extend(pixels([10, 10, 250, 20], 500));
        assert_eq!(vivid(&icon), Some(0xc81e28));
        assert_eq!(vivid(&pixels([90, 90, 90, 255], 100)), None);
    }

    #[test]
    fn old_sites_make_room() {
        let mut colors = Colors::default();
        let look = Look::plain(0xffffff, None);
        for n in 0..SITES_KEPT + 5 {
            colors.remember(format!("{n}.example"), look);
            colors.remember(format!("{n}.example"), look);
        }
        assert_eq!(colors.sites.len(), SITES_KEPT);
        assert!(!colors.sites.contains_key("0.example"));
        colors.forget();
        assert!(colors.sites.is_empty() && colors.order.is_empty());
    }
}
