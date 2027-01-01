//! Solene takes the colors of the site in front, when you ask for it.
//!
//! A script beside the page reports what it paints at the top, its
//! `theme-color` and the colors of its buttons. [`dress`] makes a theme of
//! that, which always stays readable: the site picks a hue and how light the
//! window is, never the contrast of a label.

use std::collections::{HashMap, HashSet, VecDeque};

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
const REST: f64 = 0.5;
/// Late styles and scripts have changed the page by now.
const SECOND_LOOK: f64 = 1.6;
/// A button that switches the page to dark needs a moment.
const AFTER_CLICK: f64 = 0.5;
const SITES_KEPT: usize = 200;

/// The colors of one site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    /// What the page paints next to the toolbar.
    ground: Color,
    accent: Option<Color>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Strength {
    /// The theme with a hint of the site.
    Subtle,
    /// The window continues the page.
    Full,
}

type Dress = Option<(Look, Strength)>;

#[derive(Default)]
pub(super) struct Colors {
    looks: HashMap<ViewId, Look>,
    /// By host, so that a site you know has its colors at once.
    sites: HashMap<String, Look>,
    /// Hosts in the order they came.
    order: VecDeque<String>,
    /// Look at these pages as soon as they are in front.
    due: HashSet<ViewId>,
    /// And at this one again, at this time.
    again: Option<(ViewId, f64)>,
    /// A click landed in this page.
    clicked: Option<ViewId>,
    asked_at: Option<f64>,
    old: Dress,
    now: Dress,
    /// When the change from `old` to `now` began, and how far it is.
    fade: Option<(f64, f32)>,
}

/// The page's `theme-color`, what it paints at the top, its ground, and the
/// colors of its controls with their weight.
type Report = (Option<u32>, Option<u32>, u32, Vec<(u32, f32)>);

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

    pub(super) fn clicked(&mut self, view: ViewId) {
        self.clicked = Some(view);
    }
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
    match event {
        EngineEvent::LoadStarted { view_id, url } => {
            let colors = &mut s.parts.page.colors;
            // Until the page tells, a known site has the colors of last time
            // and any other keeps what is there, so nothing flashes.
            if let Some(look) = colors.sites.get(&host_of_url(url)).copied() {
                colors.looks.insert(*view_id, look);
            }
        }
        // The title is there long before the last picture.
        EngineEvent::TitleChanged { view_id, .. }
        | EngineEvent::UrlChanged { view_id, .. }
        | EngineEvent::ThemeColorChanged { view_id, .. }
        | EngineEvent::FaviconChanged { view_id, .. }
        | EngineEvent::LoadFinished { view_id, .. } => {
            s.parts.page.colors.due.insert(*view_id);
        }
        EngineEvent::LoadFailed { view_id, .. }
        | EngineEvent::Crashed { view_id, .. }
        | EngineEvent::ViewClosed { view_id } => {
            let colors = &mut s.parts.page.colors;
            colors.looks.remove(view_id);
            colors.due.remove(view_id);
        }
        _ => {}
    }
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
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

/// What the window should look like: the colors of the page in front.
fn wanted(s: &State) -> Dress {
    let strength = match s.config.text("appearance.site_colors").as_str() {
        "subtle" => Strength::Subtle,
        "full" => Strength::Full,
        _ => return None,
    };
    let tab = s.browser.active_tab()?;
    if !is_http_or_https(&tab.url) || !lends(s, &tab.url) || tools::reader_is_open(s) {
        return None;
    }
    let look = *s.parts.page.colors.looks.get(&s.active_view()?)?;
    // A darkened page no longer shows the colors it reports. The hue is right.
    let strength = if tools::darkens(s, &tab.url) {
        Strength::Subtle
    } else {
        strength
    };
    Some((look, strength))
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
    if colors.clicked.take() == Some(view) {
        colors.again = Some((view, t + AFTER_CLICK));
    }
    let late = colors
        .again
        .is_some_and(|(of, at)| of == view && t + 0.001 >= at);
    if !late && !colors.due.contains(&view) {
        if let Some((of, at)) = colors.again
            && of == view
        {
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
    if late {
        colors.again = None;
    } else {
        colors.due.remove(&view);
        colors.again = Some((view, t + SECOND_LOOK));
        wake(tx, SECOND_LOOK);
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
            // You went somewhere else in the meantime.
            let here = s.view_url(view).is_some_and(|now| same_site(now, &url));
            let Ok(Some(report)) = serde_json::from_str::<Option<Report>>(&json) else {
                return;
            };
            if here {
                let icon = s.page(view).and_then(|page| page.icon_color);
                let look = look_of(&report, icon);
                s.parts.page.colors.looks.insert(view, look);
                if !s.private_window {
                    s.parts.page.colors.remember(host_of_url(&url), look);
                }
            }
        },
    );
}

fn wake(tx: &mut Tx, seconds: f64) {
    tx.wake_after(std::time::Duration::from_secs_f64(seconds.max(0.0)));
}

fn same_site(a: &str, b: &str) -> bool {
    host_of_url(a) == host_of_url(b)
}

/// How colorful, from 0 for gray to about 0.3.
fn chroma(color: Color) -> f32 {
    let [_, a, b, _] = color.to_oklab();
    a.hypot(b)
}

/// Enough color to call it one.
const COLORFUL: f32 = 0.055;

fn look_of((theme, top, page, marks): &Report, icon: Option<u32>) -> Look {
    let theme = theme.map(Color::srgb);
    let top = top.map(Color::srgb);
    let page = Color::srgb(*page);
    // `theme-color` is what the site wants to have around it. Many sites leave
    // an old black or white there, though, and then what you see counts.
    let ground = match (theme, top) {
        (Some(theme), Some(top)) if chroma(theme) < COLORFUL && !alike(theme, top) => top,
        (Some(theme), _) => theme,
        (None, Some(top)) => top,
        (None, None) => page,
    };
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
    Look { ground, accent }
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

fn dress(base: &ThemeTokens, look: Dress) -> ThemeTokens {
    let Some((look, strength)) = look else {
        return base.clone();
    };
    let (mut t, ground) = match strength {
        Strength::Full => {
            let ground = readable(look.ground);
            // Menus and dialogs go along with the window.
            let dark = if suits(ground, base.dark) {
                base.dark
            } else {
                !base.dark
            };
            (family(base, dark), ground)
        }
        Strength::Subtle => {
            let hue = Some(look.ground)
                .filter(|color| chroma(*color) >= COLORFUL)
                .or(look.accent);
            (base.clone(), hinted(base.window_bg, hue))
        }
    };
    let mut set = vec![("window_bg", ground)];
    if let Some(accent) = look.accent {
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

/// The theme's own ground with a little of `hue`.
fn hinted(ground: Color, hue: Option<Color>) -> Color {
    let Some(hue) = hue else { return ground };
    let [light, ..] = ground.to_oklab();
    let [_, a, b, _] = hue.to_oklab();
    let strong = a.hypot(b).max(0.001);
    let much = strong.min(if light < 0.5 { 0.022 } else { 0.02 }) / strong;
    Color::from_oklab_mapped([light, a * much, b * much, 1.0]).alpha(ground.a)
}

/// For scenes and tests: the page in front has these colors, without a fade.
pub(crate) fn show_now(s: &mut State, strength: &str, ground: u32, accent: Option<u32>) {
    let value = solene_core::Value::Text(strength.to_string());
    let _ = s.config.set("appearance.site_colors", value);
    if let Some(view) = s.active_view() {
        let look = Look {
            ground: Color::srgb(ground),
            accent: accent.map(Color::srgb),
        };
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
        let look = Look {
            ground: Color::srgb(ground),
            accent: accent.map(Color::srgb),
        };
        dress(base, Some((look, strength)))
    }

    #[test]
    fn every_site_leaves_a_theme_that_reads_well() {
        let steps = [0x00, 0x40, 0x80, 0xc0, 0xff];
        for base in [ThemeTokens::neutral_light(), ThemeTokens::neutral_dark()] {
            for strength in [Strength::Subtle, Strength::Full] {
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
        assert!(dressed(&light, Strength::Full, 0x0d1117, None).dark);
        assert!(!dressed(&light, Strength::Full, 0xffffff, None).dark);
        assert!(!dressed(&light, Strength::Subtle, 0x0d1117, None).dark);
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
            &(Some(0xffffff), Some(0x101418), 0xffffff, marks.clone()),
            None,
        );
        assert_eq!(look.ground, Color::srgb(0x101418));
        // Blue wins with two shades, and gray is no accent.
        assert_eq!(look.accent, Some(Color::srgb(0x1a73e8)));
        let look = look_of(&(Some(0xe50914), Some(0x000000), 0x000000, vec![]), None);
        assert_eq!(look.ground, Color::srgb(0xe50914));
        let look = look_of(&(None, None, 0xfafafa, vec![]), Some(0x00aa55));
        assert_eq!(look.ground, Color::srgb(0xfafafa));
        assert_eq!(look.accent, Some(Color::srgb(0x00aa55)));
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
        let look = Look {
            ground: Color::WHITE,
            accent: None,
        };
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
