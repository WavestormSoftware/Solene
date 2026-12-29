//! Pictures of a page: a part you drag, what you see, or all of it.

use std::sync::Arc;

use rune::{
    ClipboardContent, ClipboardImage, Color, Cursor, Drag, El, ImageLimits, Key, KeyEvent, Phase,
    Pixels, SurfaceFit, Tx, col, el, raster_rgba_contain, row,
};
use solene_engine::{EngineCommand, EngineEvent, ScreenshotArea};

use super::{files, jobs, problem, shown_view};
use crate::icons;
use crate::shell::{on, on_drag, on_key};
use crate::state::{Notice, State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, Tone, sp};

/// Less than this is a click that slipped.
const SMALLEST: f32 = 6.0;
/// Of the preview on the card, in points.
const CARD: f32 = 260.0;
const EDGE: f32 = 12.0;

#[derive(Default)]
pub(super) enum Shot {
    #[default]
    Off,
    /// Page points: x, y, width, height.
    Choosing(Option<[f32; 4]>),
    /// Waiting for the engine or for the picture to be cut.
    Taking,
    Ready(Picture),
}

pub(super) struct Picture {
    png: Arc<[u8]>,
    size: (u32, u32),
    preview: Option<Pixels>,
    name: String,
}

pub(super) fn choosing(s: &State) -> bool {
    matches!(s.parts.tools.shot, Shot::Choosing(_))
}

pub(super) fn start(s: &mut State, tx: &mut Tx) {
    if shown_view(s).is_none() {
        problem(s, "There is no page to take a picture of");
        return;
    }
    s.parts.tools.shot = Shot::Choosing(None);
    tx.focus_when_shown("shot-area", false);
    tx.motion(s.motion().quick());
}

pub(super) fn cancel(s: &mut State, tx: &mut Tx) {
    s.parts.tools.shot = Shot::Off;
    tx.focus("page-surface", false);
    tx.motion(s.motion().quick());
}

/// Ask the engine. `cut` is a part of the page as you see it, so scrolling and
/// zoom play no role: the picture of the visible part has the same corners.
fn take(s: &mut State, area: ScreenshotArea, cut: Option<[f32; 4]>, tx: &mut Tx) {
    let Some(view_id) = shown_view(s) else {
        return cancel(s, tx);
    };
    let [_, _, width, height] = super::area(s);
    let host = s.browser.active_tab().map(|tab| host_of_url(&tab.url));
    let name = files::dated_name(&host.unwrap_or_default(), "png");
    let scale = tx.scale();
    s.parts.tools.shot = Shot::Taking;
    tx.focus("page-surface", false);
    tx.motion(s.motion().quick());
    s.query(
        |request_id| EngineCommand::Screenshot {
            request_id,
            view_id,
            area,
            rect: None,
        },
        move |s, event| {
            let EngineEvent::ScreenshotReady { png, .. } = event else {
                s.parts.tools.shot = Shot::Off;
                return problem(s, "The page didn't give a picture");
            };
            let work = move || picture(png, cut, (width, height), scale, name);
            jobs::run(s, work, |s, made, tx| match made {
                Some(made) => {
                    s.parts.tools.shot = Shot::Ready(made);
                    tx.focus_when_shown("shot-save", false);
                    tx.motion(s.motion().standard());
                }
                None => {
                    s.parts.tools.shot = Shot::Off;
                    problem(s, "The picture is empty or too large");
                }
            });
        },
    );
}

/// Off the window's thread: cut the picture and make a small one for the card.
fn picture(
    png: Vec<u8>,
    cut: Option<[f32; 4]>,
    page: (f32, f32),
    scale: f32,
    name: String,
) -> Option<Picture> {
    let mut image = ClipboardImage::from_png(png)?;
    if let Some(part) = cut {
        let whole = image.to_rgba()?;
        let (width, height) = image.size();
        let [x, y, w, h] = in_pixels(part, page, (width, height))?;
        let line = |row: u32| {
            let start = (row as usize * width as usize + x as usize) * 4;
            start..start + w as usize * 4
        };
        let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
        for row in y..y + h {
            pixels.extend_from_slice(whole.as_raw().get(line(row))?);
        }
        image = ClipboardImage::from_rgba(w, h, &pixels)?;
    }
    let side = (CARD * scale).ceil() as u32;
    let preview = raster_rgba_contain(image.png(), side, side * 4, ImageLimits::default())
        .ok()
        .map(|(width, height, rgba)| Pixels::from_rgba(width, height, rgba));
    Some(Picture {
        size: image.size(),
        png: image.png().into(),
        preview,
        name,
    })
}

/// Page points to whole pixels of a picture of that page.
fn in_pixels(part: [f32; 4], page: (f32, f32), size: (u32, u32)) -> Option<[u32; 4]> {
    let across = size.0 as f32 / page.0.max(1.0);
    let down = size.1 as f32 / page.1.max(1.0);
    let edge = |at: f32, by: f32, most: u32| (at * by).round().clamp(0.0, most as f32) as u32;
    let (x, y) = (edge(part[0], across, size.0), edge(part[1], down, size.1));
    let right = edge(part[0] + part[2], across, size.0);
    let bottom = edge(part[1] + part[3], down, size.1);
    (right > x && bottom > y).then(|| [x, y, right - x, bottom - y])
}

fn dragged(s: &mut State, drag: &mut Drag, tx: &mut Tx) {
    if drag.cancelled {
        return;
    }
    let x = [drag.start_x, drag.x].map(|x| x.clamp(0.0, drag.w));
    let y = [drag.start_y, drag.y].map(|y| y.clamp(0.0, drag.h));
    let (left, top) = (x[0].min(x[1]), y[0].min(y[1]));
    let part = [left, top, (x[0] - x[1]).abs(), (y[0] - y[1]).abs()];
    let big = part[2] >= SMALLEST && part[3] >= SMALLEST;
    if !matches!(drag.phase, Phase::Up) {
        s.parts.tools.shot = Shot::Choosing(big.then_some(part));
    } else if big {
        take(s, ScreenshotArea::Visible, Some(part), tx);
    } else {
        s.parts.tools.shot = Shot::Choosing(None);
    }
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    match &s.parts.tools.shot {
        Shot::Choosing(part) => Some(chooser(s, t, *part)),
        Shot::Ready(picture) => Some(card(s, t, picture)),
        Shot::Off | Shot::Taking => None,
    }
}

fn chooser(s: &State, t: &ThemeTokens, part: Option<[f32; 4]>) -> El {
    let [x, y, w, h] = super::area(s);
    let shade = Color::BLACK.alpha(0.45);
    let veil = |x: f32, y: f32, w: f32, h: f32| {
        el().absolute(x, y).size(w.max(0.0), h.max(0.0)).fill(shade)
    };
    let area = el()
        .key("shot-area")
        .role("group")
        .label("Drag over the part you want")
        .absolute(x, y)
        .size(w, h)
        .clip_rounded(0.0)
        .cursor(Cursor::Crosshair)
        .focusable(true)
        .no_focus_ring()
        .on_key(on_key(|_: &mut State, event: &KeyEvent, tx: &mut Tx| {
            // Enter would press nothing here, so it leads to the buttons.
            let enter = event.key == Key::Enter;
            if enter {
                tx.focus("shot-visible", true);
            }
            enter
        }))
        .on_escape(on(cancel))
        .on_drag(on_drag(dragged));
    let Some([px, py, pw, ph]) = part else {
        return area.child(veil(0.0, 0.0, w, h)).child(bar(t, w));
    };
    let text = format!("{} × {}", pw.round(), ph.round());
    let label_w = 84.0;
    // Below the corner, or inside when that is off the page.
    let below = if py + ph + 32.0 < h {
        py + ph + 8.0
    } else {
        py + ph - 32.0
    };
    let label = row()
        .absolute((px + pw - label_w).max(px.min(w - label_w)).max(0.0), below)
        .size(label_w, 24.0)
        .center()
        .fill(t.raised)
        .child(ui::number(t, text, ui::size::SMALL, ui::MEDIUM, t.text).role("status"));
    area.child(veil(0.0, 0.0, w, py))
        .child(veil(0.0, py, px, ph))
        .child(veil(px + pw, py, w - px - pw, ph))
        .child(veil(0.0, py + ph, w, h - py - ph))
        .child(el().absolute(px, py).size(pw, ph).border(1.5, Color::WHITE))
        .child(ui::rounded(t, label, 6.0))
}

/// What you can do instead of dragging.
fn bar(t: &ThemeTokens, page: f32) -> El {
    let hint = page > 460.0;
    let mut bar = row().padding(ui::POPOVER_PAD).gap(sp(t, 4.0)).center_y();
    if hint {
        bar = bar.child(row().px(sp(t, 10.0)).child(ui::words(
            t,
            "Drag over a part, or take",
            ui::size::BODY,
            ui::REGULAR,
            t.text_secondary,
        )));
    }
    let bar = bar
        .child(ui::button(
            t,
            "shot-visible",
            "Visible part",
            Tone::Normal,
            |s, tx| take(s, ScreenshotArea::Visible, None, tx),
        ))
        .child(ui::button(
            t,
            "shot-page",
            "Whole page",
            Tone::Normal,
            |s, tx| take(s, ScreenshotArea::FullPage, None, tx),
        ))
        .child(
            IconButton::new("shot-cancel", "Cancel", &icons::X)
                .small()
                .build(t, cancel),
        );
    row()
        .absolute(0.0, EDGE)
        .w_full()
        .center()
        .child(ui::popover(t, "shot-bar", bar))
}

fn card(s: &State, t: &ThemeTokens, picture: &Picture) -> El {
    let [x, y, w, h] = super::area(s);
    let (width, height) = picture.size;
    // A whole page is far taller than a card: show its top.
    let room = (h - 160.0).clamp(80.0, 200.0);
    let tall = CARD * height as f32 / width.max(1) as f32;
    let small = (width as f32).min(CARD);
    let shown = tall.min(room).min(height as f32).max(24.0);
    let mut frame = row()
        .w(CARD)
        .h(shown.max(48.0))
        .center()
        .clip_rounded(0.0)
        .fill(t.control_hover)
        .role("image")
        .label(format!("Screenshot, {width} by {height} pixels"));
    if let Some(preview) = &picture.preview {
        let fit = if tall > room {
            SurfaceFit::Fill
        } else {
            SurfaceFit::Fit
        };
        let whole = el().size(small, if tall > room { tall } else { shown });
        frame = frame.items_start().child(whole.pixels_fit(preview, fit));
    } else {
        frame = frame.child(ui::glyph(&icons::IMAGE, 24.0, t.text_muted));
    }
    let note = format!(
        "{width} × {height}, {}",
        solene_services::filenames::size_text(picture.png.len() as u64)
    );
    let body = col()
        .role("dialog")
        .label("Screenshot")
        .padding(sp(t, 12.0))
        .gap(sp(t, 12.0))
        .child(ui::rounded(t, frame, ui::item_radius(t)))
        .child(row().w(CARD).center_y().child(ui::number(
            t,
            note,
            ui::size::SMALL,
            ui::REGULAR,
            t.text_secondary,
        )))
        .child(
            row()
                .w(CARD)
                .gap(sp(t, 8.0))
                .child(ui::button(t, "shot-save", "Save", Tone::Primary, save))
                .child(ui::button(t, "shot-copy", "Copy", Tone::Normal, copy))
                .child(ui::grow())
                .child(ui::button(
                    t,
                    "shot-discard",
                    "Discard",
                    Tone::Quiet,
                    cancel,
                )),
        );
    let wide = CARD + 24.0;
    let high = shown.max(48.0) + 24.0 + 24.0 + 16.0 + ui::CONTROL;
    ui::popover(t, "shot-card", body)
        .absolute(
            (x + w - wide - EDGE).max(0.0),
            (y + h - high - EDGE).max(0.0),
        )
        .on_escape(on(cancel))
}

fn save(s: &mut State, tx: &mut Tx) {
    let Shot::Ready(picture) = &s.parts.tools.shot else {
        return;
    };
    let Some(folder) = files::downloads(s) else {
        return problem(s, "There is no folder for downloads");
    };
    let (png, name) = (Arc::clone(&picture.png), picture.name.clone());
    let work = move || files::write_new(&folder, &name, &png);
    jobs::run(s, work, |s, written, tx| match written {
        Ok(path) => {
            files::saved(s, path);
            if matches!(s.parts.tools.shot, Shot::Ready(_)) {
                cancel(s, tx);
            }
        }
        // The card stays, so the picture isn't lost.
        Err(error) => problem(s, format!("The picture wasn't saved: {error}")),
    });
    tx.request_poll();
}

fn copy(s: &mut State, tx: &mut Tx) {
    let Shot::Ready(picture) = &s.parts.tools.shot else {
        return;
    };
    let Some(image) = ClipboardImage::from_png(Arc::clone(&picture.png)) else {
        return problem(s, "The picture can't be copied");
    };
    tx.copy_rich(ClipboardContent::new("").with_image(image));
    cancel(s, tx);
    s.notify(Notice::new("Copied the picture").icon(&icons::COPY));
}

pub(super) fn scene(s: &mut State, part: Option<[f32; 4]>) {
    super::scene_page(s, 11);
    s.parts.tools.shot = Shot::Choosing(part);
}

/// A made-up picture: stripes on paper.
pub(super) fn scene_card(s: &mut State, width: u32, height: u32) {
    super::scene_page(s, 11);
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let ink = y % 48 < 14 && x > 60 && x < width - 60 - (y / 48 * 97) % 300;
            let tone = if ink { 0xc8 } else { 0xf8 };
            pixels.extend_from_slice(&[tone, tone, 0xf4, 0xff]);
        }
    }
    let Some(image) = ClipboardImage::from_rgba(width, height, &pixels) else {
        return;
    };
    let name = "en.wikipedia.org.png".to_string();
    if let Some(made) = picture(image.png().to_vec(), None, (1.0, 1.0), 2.0, name) {
        s.parts.tools.shot = Shot::Ready(made);
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::*;
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let pixels: Vec<u8> = (0..width * height)
            .flat_map(|n| [(n % width) as u8, (n / width) as u8, 0, 255])
            .collect();
        ClipboardImage::from_rgba(width, height, &pixels)
            .unwrap()
            .png()
            .to_vec()
    }

    /// Answer the one question that is open.
    fn answer(rt: &mut Rt, width: u32, height: u32) -> ScreenshotArea {
        let sent = rt.take();
        let [
            EngineCommand::Screenshot {
                request_id,
                view_id,
                area,
                rect: None,
            },
        ] = sent.as_slice()
        else {
            panic!("{sent:?}");
        };
        rt.tell(EngineEvent::ScreenshotReady {
            request_id: *request_id,
            view_id: *view_id,
            width,
            height,
            png: png(width, height),
        });
        rt.wait();
        *area
    }

    fn size(rt: &Rt) -> (u32, u32) {
        match &rt.rt.state.parts.tools.shot {
            Shot::Ready(picture) => picture.size,
            _ => panic!("no picture"),
        }
    }

    #[test]
    fn a_dragged_part_is_cut_from_what_you_see() {
        let page = (400.0, 200.0);
        assert_eq!(
            in_pixels([10.0, 20.0, 30.0, 40.0], page, (800, 400)),
            Some([20, 40, 60, 80])
        );
        // Rounding never leaves the picture.
        assert_eq!(
            in_pixels([390.0, 190.0, 20.0, 20.0], page, (800, 400)),
            Some([780, 380, 20, 20])
        );
        assert_eq!(in_pixels([5.0, 5.0, 0.1, 9.0], page, (400, 200)), None);

        let part = Some([10.0, 5.0, 4.0, 3.0]);
        let made = picture(png(40, 20), part, (40.0, 20.0), 1.0, String::new()).unwrap();
        let image = ClipboardImage::from_png(made.png)
            .unwrap()
            .to_rgba()
            .unwrap();
        assert_eq!(image.dimensions(), (4, 3));
        assert_eq!(image.as_raw()[..4], [10, 5, 0, 255]);
        assert!(picture(b"no".to_vec(), None, page, 1.0, String::new()).is_none());
    }

    #[test]
    fn a_drag_takes_a_picture_that_can_be_copied() {
        let mut rt = Rt::with_page(5);
        let [x, y, w, h] = super::super::area(&rt.rt.state);
        rt.act("page.screenshot");
        assert_eq!(rt.focused().as_deref(), Some("shot-area"));
        rt.drag((x + 100.0, y + 100.0), (x + 103.0, y + 102.0));
        assert!(rt.take().is_empty() && rt.shows("shot-area"));
        rt.drag((x + 300.0, y + 260.0), (x + 100.0, y + 100.0));
        assert_eq!(answer(&mut rt, w as u32, h as u32), ScreenshotArea::Visible);
        assert_eq!(size(&rt), (200, 160));
        assert_eq!(rt.focused().as_deref(), Some("shot-save"));
        rt.click("shot-copy");
        let copy = rt.rt.take_copy_request().unwrap();
        assert_eq!(copy.content().image().unwrap().size(), (200, 160));
        assert!(!rt.shows("shot-card"));
    }

    #[test]
    fn a_whole_page_is_saved_where_downloads_go() {
        let folder = std::env::temp_dir().join(format!("solene-shot-{}", std::process::id()));
        let mut rt = Rt::with_page(5);
        let path = folder.to_string_lossy().to_string();
        rt.change(|s, _| {
            s.config
                .set("downloads.folder", solene_core::settings::Value::text(path));
        });
        rt.act("page.screenshot");
        rt.click("shot-page");
        assert_eq!(answer(&mut rt, 30, 900), ScreenshotArea::FullPage);
        rt.click("shot-save");
        rt.wait();
        assert!(!rt.shows("shot-card"));
        let files: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(files.len(), 1);
        let name = files[0].file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("example.com 20") && name.ends_with(".png"));
        assert_eq!(std::fs::read(&files[0]).unwrap(), png(30, 900));
        assert!(rt.notices().contains(&format!("Saved {name}")));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn it_can_be_left_and_says_when_it_fails() {
        let mut rt = Rt::with_page(5);
        rt.act("page.screenshot");
        rt.press(Key::Escape);
        assert!(!rt.shows("shot-area"));
        assert_eq!(rt.focused().as_deref(), Some("page-surface"));
        rt.act("page.screenshot");
        rt.click("shot-visible");
        rt.refuse();
        assert_eq!(rt.notices(), ["The page didn't give a picture"]);
        assert!(!rt.shows("shot-card"));

        let mut rt = Rt::new();
        rt.act("page.screenshot");
        assert!(!rt.shows("shot-area"));
        assert_eq!(rt.notices(), ["There is no page to take a picture of"]);
    }
}
