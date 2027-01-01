//! What lies behind the start page when it isn't the sky: a picture of the
//! user, or the theme's plain ground. Also how light each spot is, so that text
//! can pick its color.

use std::io::ErrorKind;
use std::path::Path;
use std::sync::{Arc, Mutex};

use rune::{Color, El, Pixels, SurfaceFit, Transition, el};

use super::light::{Light, Place, hex, sky_at};
use crate::state::State;
use crate::theme::{ThemeTokens, blend, contrast};

/// Larger than most screens need; anything bigger is scaled down once.
const MAX_SIDE: u32 = 3840;
const MAX_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Sky,
    Plain,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Trouble {
    Gone,
    Unreadable,
}

#[derive(Clone)]
pub(crate) struct Picture {
    pixels: Pixels,
    /// Black over the picture, just enough for white text.
    tint: f32,
    /// The lightest spot with the tint on it.
    lightest: Color,
}

type Loaded = Result<Picture, Trouble>;

#[derive(Default)]
pub(crate) struct Image {
    path: String,
    /// Filled by the thread that reads the file.
    slot: Arc<Mutex<Option<Loaded>>>,
    pub loaded: Option<Loaded>,
}

pub(super) fn kind(s: &State) -> Kind {
    match s.config.text("start.background").as_str() {
        "plain" => Kind::Plain,
        "image" if !s.config.text("start.image").trim().is_empty() => Kind::Image,
        _ => Kind::Sky,
    }
}

/// Starts reading a new picture and picks up a finished one. True when the
/// page looks different.
pub(super) fn tend(s: &mut State, opened: bool) -> bool {
    if kind(s) != Kind::Image || s.private_window {
        let had = s.parts.start.image.loaded.is_some();
        s.parts.start.image = Image::default();
        return had;
    }
    let path = s.config.text("start.image").trim().to_string();
    let waker = s.waker();
    let image = &mut s.parts.start.image;
    // A file that was gone may be back when the page opens again.
    let again = opened && matches!(image.loaded, Some(Err(_)));
    if image.path != path || again {
        let slot = Arc::new(Mutex::new(None));
        *image = Image {
            path: path.clone(),
            slot: slot.clone(),
            loaded: None,
        };
        std::thread::spawn(move || {
            let loaded = load(Path::new(&path));
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(loaded);
            }
            if let Some(waker) = waker {
                waker();
            }
        });
        return true;
    }
    let done = image.slot.lock().ok().and_then(|mut slot| slot.take());
    let changed = done.is_some();
    if changed {
        image.loaded = done;
    }
    changed
}

/// Reads the picture at once, for a snapshot that can't wait for the thread.
pub(super) fn load_now(s: &mut State) {
    let path = s.config.text("start.image").trim().to_string();
    let loaded = Some(load(Path::new(&path)));
    s.parts.start.image = Image {
        path,
        loaded,
        ..Image::default()
    };
}

fn load(path: &Path) -> Loaded {
    let trouble = |error: std::io::Error| match error.kind() {
        ErrorKind::NotFound => Trouble::Gone,
        _ => Trouble::Unreadable,
    };
    let about = std::fs::metadata(path).map_err(trouble)?;
    if !about.is_file() || about.len() > MAX_BYTES {
        return Err(Trouble::Unreadable);
    }
    let bytes = std::fs::read(path).map_err(trouble)?;
    let limits = rune::ImageLimits::default();
    let (w, h, rgba) = rune::raster_rgba_contain(&bytes, MAX_SIDE, MAX_SIDE, limits)
        .map_err(|_| Trouble::Unreadable)?;
    let lightest = lightest(w as usize, h as usize, &rgba);
    let (tint, lightest) = tint(lightest);
    Ok(Picture {
        pixels: Pixels::from_rgba(w, h, rgba),
        tint,
        lightest,
    })
}

/// The lightest patch of the picture, by the average of small squares.
fn lightest(w: usize, h: usize, rgba: &[u8]) -> Color {
    let side = (w.max(h) / 96).max(1);
    let mut best = (f32::MAX, Color::BLACK);
    for top in (0..h).step_by(side) {
        for left in (0..w).step_by(side) {
            let mut sum = [0_u32; 3];
            let mut count = 0;
            for y in top..(top + side).min(h) {
                for x in left..(left + side).min(w) {
                    let at = (y * w + x) * 4;
                    for (sum, part) in sum.iter_mut().zip(&rgba[at..at + 3]) {
                        *sum += u32::from(*part);
                    }
                    count += 1;
                }
            }
            let [r, g, b] = sum.map(|sum| sum / count.max(1));
            let patch = hex(r << 16 | g << 8 | b);
            let ratio = contrast(Color::WHITE, patch);
            if ratio < best.0 {
                best = (ratio, patch);
            }
        }
    }
    best.1
}

/// How much black white text needs over this color, and what that gives.
fn tint(ground: Color) -> (f32, Color) {
    (2..=20)
        .map(|step| step as f32 * 0.05)
        .map(|alpha| (alpha, blend(Color::BLACK.alpha(alpha), ground)))
        .find(|(_, mixed)| contrast(Color::WHITE, *mixed) >= 4.8)
        .unwrap_or((1.0, Color::BLACK))
}

/// How light the page is at a spot.
pub(super) enum Ground<'a> {
    Sky(&'a Light, &'a Place),
    Wave(&'a Place, &'a ThemeTokens),
    Flat(Color),
}

impl Ground<'_> {
    /// The sky goes by its own hour, so light text stays on it in any theme.
    pub(super) fn is_sky(&self) -> bool {
        matches!(self, Ground::Sky(..))
    }

    pub(super) fn at(&self, x: f32, y: f32) -> Color {
        match self {
            Ground::Sky(light, place) => sky_at(light, place, x, y),
            Ground::Wave(place, t) => super::wave::at(place, t, x, y),
            Ground::Flat(color) => *color,
        }
    }
}

/// The picture, or the dark that waits for it.
pub(super) fn picture(loaded: Option<&Picture>) -> (El, Color) {
    let waiting = hex(0x14161c);
    let base = el()
        .key("start-picture")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(waiting)
        .a11y_hidden();
    let Some(picture) = loaded else {
        return (base, waiting);
    };
    let shown = el()
        .key("start-picture-shown")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pixels_fit(&picture.pixels, SurfaceFit::Fill)
        .transition(Transition::opacity());
    let shade = el()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(Color::BLACK.alpha(picture.tint));
    (base.child(shown).child(shade), picture.lightest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_picture_is_tinted_enough_for_white_text() {
        for value in [0x000000, 0xffffff, 0xffff00, 0x00ffff, 0x808080, 0xff0000] {
            let [_, r, g, b] = u32::to_be_bytes(value);
            // One light patch in a dark picture still counts.
            let mut rgba = [0, 0, 0, 255].repeat(192 * 100);
            for y in 40..60 {
                for x in 40..60 {
                    let at = (y * 192 + x) * 4;
                    rgba[at..at + 3].copy_from_slice(&[r, g, b]);
                }
            }
            let (alpha, mixed) = tint(lightest(192, 100, &rgba));
            assert!(contrast(Color::WHITE, mixed) >= 4.5, "{value:x}");
            assert!(alpha <= 0.6, "{value:x} needs {alpha}");
        }
    }

    #[test]
    fn a_missing_and_a_broken_file_are_told_apart() {
        let missing = std::env::temp_dir().join("solene-no-such-picture.png");
        assert_eq!(load(&missing).err(), Some(Trouble::Gone));
        let name = format!("solene-broken-{}.png", std::process::id());
        let broken = std::env::temp_dir().join(name);
        std::fs::write(&broken, b"not a picture").unwrap();
        assert_eq!(load(&broken).err(), Some(Trouble::Unreadable));
        std::fs::remove_file(&broken).unwrap();
    }
}
