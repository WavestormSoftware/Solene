//! Small pictures of pages, and the card that shows one next to its tab.

use std::time::Duration;

use rune::{Align, El, Pixels, Side, SurfaceFit, Tx, col, el};
use solene_core::{TabId, TabState, ViewId};
use solene_engine::{CpuFrame, EngineCommand, EngineEvent, PixelFormat};

use super::layout::Form;
use super::row;
use crate::icons;
use crate::shell::on1;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, size};

const WIDTH: usize = 320;
const HEIGHT: usize = 200;

/// The last frame of a page, small. It becomes a picture when someone looks.
pub(super) struct Latest {
    tab: TabId,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

/// A frame on the GPU can't be read here, so the engine makes the picture:
/// once the page is quiet for a moment, or now and then while it moves.
const QUIET: f64 = 0.7;
const BUSY: f64 = 8.0;

#[derive(Default)]
pub(super) struct Due {
    /// The page in front changed since the last look.
    painted: bool,
    /// When it changed first and when to take the picture, in poll time.
    at: Option<(f64, f64)>,
}

/// The top of a frame at a small size. Four samples a pixel: it runs for
/// every frame, so it may cost next to nothing.
fn shrink(frame: &CpuFrame, mut out: Vec<u8>) -> Option<(u32, u32, Vec<u8>)> {
    let (w, h, stride) = (
        frame.width as usize,
        frame.height as usize,
        frame.stride as usize,
    );
    if w < 2 || h < 2 || stride < w * 4 || frame.pixels.len() < stride * (h - 1) + w * 4 {
        return None;
    }
    let width = WIDTH.min(w);
    let height = (h * width / w).clamp(1, HEIGHT);
    let swap = !matches!(
        frame.format,
        PixelFormat::Rgbx8888 | PixelFormat::Rgba8888Premultiplied
    );
    out.clear();
    out.reserve(width * height * 4);
    for y in 0..height {
        let rows = [(4 * y + 1) * w, (4 * y + 3) * w].map(|at| (at / (4 * width)).min(h - 1));
        for x in 0..width {
            let columns = [4 * x + 1, 4 * x + 3].map(|at| (at * w / (4 * width)).min(w - 1));
            let mut sum = [0u32; 3];
            for row in rows {
                for column in columns {
                    let at = row * stride + column * 4;
                    for (sum, byte) in sum.iter_mut().zip(&frame.pixels[at..at + 3]) {
                        *sum += u32::from(*byte);
                    }
                }
            }
            let [a, b, c] = sum.map(|sum| (sum / 4) as u8);
            out.extend(if swap { [c, b, a, 255] } else { [a, b, c, 255] });
        }
    }
    Some((width as u32, height as u32, out))
}

impl State {
    /// A frame came in that is about to be shown.
    pub(crate) fn note_picture(&mut self, view: ViewId, frame: &CpuFrame) {
        if !self.config.on("tabs.previews") {
            return;
        }
        let Some(tab) = self.tab_for_view(view) else {
            return;
        };
        if self
            .parts
            .tabs
            .latest
            .as_ref()
            .is_some_and(|l| l.tab != tab)
        {
            self.keep_picture();
        }
        let spare = self.parts.tabs.latest.take().map(|latest| latest.rgba);
        if let Some((width, height, rgba)) = shrink(frame, spare.unwrap_or_default()) {
            self.parts.tabs.latest = Some(Latest {
                tab,
                width,
                height,
                rgba,
            });
        }
    }

    /// The page in front changed on the GPU.
    pub(crate) fn picture_changed(&mut self, view: ViewId) {
        if self.active_view() == Some(view) {
            self.parts.tabs.due.painted = true;
        }
    }

    pub(super) fn poll_picture(&mut self, t: f64, tx: &mut Tx) {
        let due = &mut self.parts.tabs.due;
        if std::mem::take(&mut due.painted) {
            let first = due.at.map_or(t, |(first, _)| first);
            due.at = Some((first, (t + QUIET).min(first + BUSY)));
        }
        let Some((_, at)) = due.at else {
            return;
        };
        if t < at {
            tx.wake_after(Duration::from_secs_f64(at - t));
            return;
        }
        due.at = None;
        self.take_picture();
    }

    /// Ask for a small picture of the page in front. Only a shown page has one.
    fn take_picture(&mut self) {
        if !self.config.on("tabs.previews") {
            return;
        }
        let Some((tab, view_id)) = self
            .browser
            .active_tab()
            .and_then(|tab| Some((tab.id, tab.shown_view()?)))
            .filter(|(_, view)| self.view_is_visible(*view))
        else {
            return;
        };
        self.query(
            |request_id| EngineCommand::Thumbnail {
                request_id,
                view_id,
                width: WIDTH as u32,
                height: HEIGHT as u32,
            },
            move |s, event| {
                // A page that went away or hid in the meantime keeps its old picture.
                let EngineEvent::ThumbnailReady {
                    width,
                    height,
                    rgba,
                    ..
                } = event
                else {
                    return;
                };
                if s.tab_for_view(view_id) == Some(tab)
                    && rgba.len() == width as usize * height as usize * 4
                {
                    let picture = Pixels::from_rgba(width, height, rgba);
                    s.parts.tabs.pictures.insert(tab, picture);
                }
            },
        );
    }

    pub(super) fn keep_picture(&mut self) {
        let browser = &self.browser;
        let ui = &mut self.parts.tabs;
        if let Some(latest) = ui.latest.take() {
            let picture = Pixels::from_rgba(latest.width, latest.height, latest.rgba);
            ui.pictures.insert(latest.tab, picture);
        }
        ui.pictures.retain(|id, _| browser.tab(*id).is_some());
    }

    fn hover_tab(&mut self, id: TabId, inside: bool, tx: &mut Tx) {
        let quiet = self.parts.tabs.held.is_some() || self.parts.tabs.menu.is_some();
        let shown = self.parts.tabs.preview;
        let next = match (inside, shown) {
            (true, _) if quiet || self.browser.active_tab_id() == Some(id) => None,
            (true, _) => Some(id),
            // Another tab can have taken the card over already.
            (false, Some(other)) if other != id => shown,
            (false, _) => None,
        };
        if next == shown {
            tx.live_only();
            return;
        }
        self.keep_picture();
        self.parts.tabs.preview = next;
        tx.motion(self.motion().standard());
    }
}

/// Shows the card after a moment, or at once when one is up already.
pub(super) fn watch(s: &State, element: El, id: TabId) -> El {
    if !s.config.on("tabs.previews") {
        return element;
    }
    let wait = if s.parts.tabs.preview.is_some() {
        40
    } else {
        450
    };
    element
        .on_hover_change(on1(move |s: &mut State, inside, tx| {
            s.hover_tab(id, inside, tx);
        }))
        .hover_delays(Duration::from_millis(wait), Duration::from_millis(60))
}

fn state_line(s: &State, tab: &TabState) -> Option<(&'static rune::Icon, &'static str)> {
    if tab.muted {
        Some((&icons::VOLUME_X, "Muted"))
    } else if row::plays(s, tab) {
        Some((&icons::VOLUME_2, "Playing sound"))
    } else if tab.is_loading() {
        None
    } else if tab.is_asleep() {
        Some((&icons::MOON, "Asleep"))
    } else {
        None
    }
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    if s.address_focused {
        return None;
    }
    let id = s.parts.tabs.preview?;
    let tab = s.browser.tab(id)?;
    let host = match s.extension_of_page(&tab.url) {
        Some(name) => format!("Extension: {name}"),
        None => host_of_url(&tab.url),
    };
    let mut words = col().w_full().px(12.0).py(9.0).gap(2.0).child(
        ui::plain(t, row::title(tab), size::BODY, MEDIUM, t.text)
            .w_full()
            .max_lines(2),
    );
    let mut line = row_line();
    if !host.is_empty() {
        line = line.child(
            ui::plain(t, host, size::SMALL, REGULAR, t.text_muted)
                .min_w(0.0)
                .truncate_fade(),
        );
    }
    if let Some((icon, name)) = state_line(s, tab) {
        line = line
            .child(ui::glyph(icon, 13.0, t.text_muted))
            .child(ui::plain(t, name, size::SMALL, REGULAR, t.text_muted).nowrap());
    }
    words = words.child(line);
    // The clip has its own element: on the card it would cut off the shadow.
    let mut inside = col().w_full().clip_rounded(ui::popover_radius(t));
    if let Some(picture) = s.parts.tabs.pictures.get(&id) {
        inside = inside
            .child(
                el().w_full()
                    .h(150.0)
                    .pixels_fit(picture, SurfaceFit::Fill)
                    .a11y_hidden(),
            )
            .child(ui::rule(t));
    }
    let frame = s.tab_frame(s.drawn_sidebar_width());
    let (side, align, gap) = match frame.form {
        Form::Top => (Side::Bottom, Align::Start, 6.0),
        _ => (s.away_from_sidebar(), Align::Start, 12.0),
    };
    let card = col().w(260.0).role("tooltip").child(inside.child(words));
    Some(
        ui::popover(t, "tab-preview", card)
            // It must never get in the way of the pointer.
            .inert()
            .anchored(row::key(id), side, align, gap),
    )
}

fn row_line() -> El {
    rune::row().w_full().gap(6.0).center_y()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrink_keeps_colours_and_shape() {
        let (w, h) = (1280u32, 1600u32);
        let mut pixels = Vec::new();
        for y in 0..h {
            for _ in 0..w {
                // Blue on top, red further down.
                pixels.extend(if y < 400 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                });
            }
        }
        let frame = CpuFrame {
            width: w,
            height: h,
            stride: w * 4,
            format: PixelFormat::Bgra8888Premultiplied,
            pixels,
        };
        let (width, height, rgba) = shrink(&frame, Vec::new()).unwrap();
        assert_eq!((width, height), (320, 200));
        assert_eq!(rgba[..4], [0, 0, 255, 255]);
        assert_eq!(rgba[rgba.len() - 4..], [255, 0, 0, 255]);
    }
}
