//! States of the page area for snapshots. The page itself is a plain picture
//! that only exists here.

use solene_core::{FrameId, LoadState, TabId, ViewId};
use solene_engine::{CpuFrame, EngineEvent, FrameData, PixelFormat, ViewportSize};

use super::{link, loading, problems};
use crate::state::{SceneEntry, State, scene_single_page};

pub(super) const SCENES: &[SceneEntry] = &[
    ("page-loaded", |s| {
        picture(s, "Field notes", "https://almanac.example/notes", 1);
    }),
    ("page-loading", |s| {
        let id = picture(s, "Field notes", "https://almanac.example/notes", 1);
        set_load(
            s,
            id,
            LoadState::Loading {
                progress: Some(0.55),
            },
        );
        loading::show_now(s, id, 0.55);
    }),
    ("page-blank", |s| {
        let load = LoadState::Loading {
            progress: Some(0.2),
        };
        single(s, "https://almanac.example/", load);
        let id = s.browser.active_tab_id().unwrap_or(TabId::new(1));
        loading::show_now(s, id, 0.2);
    }),
    ("page-error", |s| {
        failed(s, "https://almanak.example/", "Unable to resolve host")
    }),
    ("page-error-details", |s| {
        failed(
            s,
            "https://almanac.example/a/very/long/path",
            "Timeout reached",
        );
        let id = s.browser.active_tab_id().unwrap_or(TabId::new(1));
        problems::unfold(s, id, 0);
    }),
    ("page-error-offline", |s| {
        failed(s, "https://almanac.example/", "No internet")
    }),
    ("page-error-refused", |s| {
        failed(s, "http://localhost:8080/", "Unable to connect")
    }),
    ("page-error-proxy", |s| {
        failed(s, "https://almanac.example/", "Unable to resolve proxy")
    }),
    ("page-error-certificate", |s| {
        failed(
            s,
            "https://expired.example/",
            "The server's certificate has expired",
        );
    }),
    ("page-error-blocked", |s| {
        failed(
            s,
            "https://tracker.example/",
            "Blocked by the content blocker",
        );
    }),
    ("page-error-https", |s| {
        failed(s, "http://old.example/", "HTTPS-only")
    }),
    ("page-error-file", |s| {
        failed(s, "file:///home/me/notes.html", "Can’t reach file")
    }),
    ("page-crashed", |s| crashed(s, 1)),
    ("page-crashed-again", |s| crashed(s, 3)),
    ("page-link", |s| {
        picture(s, "Field notes", "https://almanac.example/notes", 1);
        let url = "https://almanac.example/2026/a-long-walk-along-the-coast-in-the-rain/part/2?from=notes&view=full#start";
        link::show_now(s, ViewId::new(1), url);
    }),
    ("page-fullscreen", |s| {
        picture(s, "Film", "https://film.example/", 1);
        s.page_mut(ViewId::new(1)).fullscreen = true;
        s.sync_view_state();
    }),
    ("extension-window", |s| {
        let url = "moz-extension://5b0f7a52-4c1e/popup/index.html";
        picture(s, "Choose a passkey", url, 1);
        s.show_as_popup("Bitwarden");
    }),
    ("extension-window-site", |s| {
        picture(s, "Sign in", "https://vault.example/login", 1);
        s.show_as_popup("Bitwarden");
    }),
    ("site-colors-dark", |s| {
        colored(s, "full", 0x0d1117, 0x2f81f7)
    }),
    ("site-colors-red", |s| {
        colored(s, "full", 0xc4302b, 0xffd21e)
    }),
    ("site-colors-gray", |s| {
        colored(s, "full", 0x808080, 0x00a884)
    }),
    ("site-colors-white", |s| {
        colored(s, "full", 0xffffff, 0x1a73e8)
    }),
    ("site-colors-subtle", |s| {
        colored(s, "subtle", 0x14532d, 0x16a34a)
    }),
    ("split", |s| {
        let left = picture(s, "Field notes", "https://almanac.example/notes", 1);
        let right = add(s, "Tide tables", "https://tides.example/", 2);
        s.browser.select_tab(left);
        s.split_with(left, right);
        // A hidden page loses its picture, so paint once both are visible.
        paint(s, left, 1);
        paint(s, right, 2);
        s.sync_address_text_now();
    }),
    ("split-error", |s| {
        let left = picture(s, "Field notes", "https://almanac.example/notes", 1);
        let right = s.browser.new_tab("https://tides.example/", "Tide tables");
        s.browser.fail_load(right, "Timeout reached");
        s.browser.select_tab(right);
        s.split_with(left, right);
        s.sync_address_text_now();
    }),
];

fn single(s: &mut State, url: &str, load: LoadState) {
    let title = crate::state::host_of_url(url);
    scene_single_page(s, &title, url, load);
}

/// A page that lends its colors to the window.
fn colored(s: &mut State, strength: &str, ground: u32, accent: u32) {
    picture(s, "Field notes", "https://almanac.example/notes", 1);
    super::colors::show_now(s, strength, ground, Some(accent));
}

fn failed(s: &mut State, url: &str, message: &str) {
    let message = message.to_string();
    single(s, url, LoadState::Failed { message });
}

fn crashed(s: &mut State, times: u32) {
    let message = "web content process crashed".to_string();
    single(
        s,
        "https://almanac.example/",
        LoadState::Crashed { message },
    );
    if let Some(id) = s.browser.active_tab_id()
        && times > 1
    {
        problems::unfold(s, id, times);
    }
}

fn set_load(s: &mut State, id: TabId, load: LoadState) {
    if let Some(tab) = s.browser.tab_mut(id) {
        tab.navigation.load = load;
    }
}

/// One tab with a painted page.
fn picture(s: &mut State, title: &str, url: &str, view: u64) -> TabId {
    single(s, url, LoadState::Loaded);
    let id = s.browser.active_tab_id().unwrap_or(TabId::new(1));
    s.browser.set_title(id, title);
    paint(s, id, view);
    id
}

fn add(s: &mut State, title: &str, url: &str, view: u64) -> TabId {
    let id = s.browser.new_tab(url, title);
    set_load(s, id, LoadState::Loaded);
    s.browser.select_tab(id);
    paint(s, id, view);
    id
}

fn paint(s: &mut State, id: TabId, view: u64) {
    let view_id = ViewId::new(view);
    s.browser.set_view(id, Some(view_id));
    let size = ViewportSize::new(2560, 1600, 1.0);
    s.page_was_told(view_id, size);
    s.sync_view_state();
    let frame = EngineEvent::FrameReady {
        view_id,
        frame_id: FrameId::new(view),
        frame: FrameData::Cpu(sheet(size.width, size.height)),
    };
    s.handle_engine_event(frame);
}

/// A white sheet with a dark one pixel frame and lines of gray, so stretching,
/// seams and cut edges are easy to see.
fn sheet(width: u32, height: u32) -> CpuFrame {
    let mut pixels = vec![255u8; (width * height * 4) as usize];
    let mut block = |x0: u32, y0: u32, w: u32, h: u32, gray: u8| {
        for y in y0..(y0 + h).min(height) {
            for x in x0..(x0 + w).min(width) {
                let at = ((y * width + x) * 4) as usize;
                pixels[at..at + 3].fill(gray);
            }
        }
    };
    block(0, 0, width, 1, 40);
    block(0, 0, 1, height, 40);
    block(64, 72, 420, 28, 60);
    for line in 0..34 {
        let width = if line % 6 == 5 {
            260
        } else {
            620 - (line * 37) % 90
        };
        block(64, 140 + line * 28 + (line / 6) * 24, width, 8, 205);
    }
    CpuFrame {
        width,
        height,
        stride: width * 4,
        format: PixelFormat::Bgra8888Premultiplied,
        pixels,
    }
}
