//! Picture in picture: a small window with one video and nothing else.

use std::f32::consts::PI;

use rune::{Color, Cx, Drag, El, Key, KeyEvent, Phase, PointerEvent, SurfaceFit, Tx, col, el, row};
use solene_core::{LoadState, TabId, TabState, Trail, ViewId};
use solene_engine::{
    EngineCommand, EngineEvent, KeyModifiers, MouseButton, MouseButtons, MouseEventType,
};

use crate::icons;
use crate::shell::{Ask, Open, Shell, on_drag, on_key, on1};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton};

/// The page of a video has its own controls along the bottom. A press there is
/// for them, and anywhere else it moves the window.
const CONTROLS: f32 = 56.0;
const TOP: f32 = 44.0;
/// Less than this is a click by an unsteady hand.
const SLOP: f32 = 5.0;

/// What makes a window one for a video.
pub(crate) struct Video {
    view: ViewId,
    /// The page it came from.
    owner: ViewId,
    press: Press,
    /// The size the video asks for.
    wants: Option<(f32, f32)>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Press {
    #[default]
    None,
    Page,
    Window {
        x: f32,
        y: f32,
        moved: bool,
    },
}

impl State {
    pub(crate) fn is_video_window(&self) -> bool {
        self.video.is_some()
    }

    pub(crate) fn on_video_event(&mut self, event: EngineEvent) -> bool {
        match event {
            EngineEvent::VideoWindowOpened {
                view_id,
                video,
                width,
                height,
            } => self.ask(Ask::Window(Open::Video {
                view: video,
                owner: view_id,
                size: (width as f32, height as f32),
            })),
            EngineEvent::VideoWindowResized {
                view_id,
                width,
                height,
            } => {
                if let Some(video) = self.video.as_mut().filter(|video| video.view == view_id) {
                    video.wants = Some((width as f32, height as f32));
                }
            }
            _ => {}
        }
        false
    }

    /// Fill a new window with a video.
    pub(crate) fn become_video(&mut self, view: ViewId, owner: ViewId) -> TabState {
        self.video = Some(Video {
            view,
            owner,
            press: Press::None,
            wants: None,
        });
        let mut tab = TabState::new(TabId::new(0));
        tab.title = "Picture in picture".into();
        tab.url = "about:blank".into();
        tab.trail = Trail::web(tab.url.clone(), tab.title.clone());
        tab.view = Some(view);
        tab.navigation.load = LoadState::Loaded;
        tab
    }

    /// Stop the video, or let it go on in its tab.
    fn leave_video(&mut self, keep_playing: bool) {
        let Some(video) = &self.video else { return };
        let (view_id, owner) = (video.view, video.owner);
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::CloseVideoWindow {
            request_id,
            view_id,
            keep_playing,
        });
        if keep_playing {
            self.ask(Ask::ShowPage(owner));
        }
    }
}

/// Follow the video: take its shape, and go when it goes.
pub(crate) fn poll(s: &mut State, tx: &mut Tx) {
    let Some(video) = &mut s.video else { return };
    let view = video.view;
    if let Some(size) = video.wants.take() {
        tx.set_window_size_limits(Some(smallest(size)), None);
        tx.resize_window(size);
    }
    if s.tab_for_view(view).is_none() {
        tx.close_window();
    }
}

/// Half the size it opens with, but never too narrow for the buttons.
pub(crate) fn smallest((width, height): (f32, f32)) -> (f32, f32) {
    let factor = (160.0 / width.max(1.0)).max(0.5);
    (width * factor, height * factor)
}

pub(crate) fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let action = crate::state::action_for_key(s, ev);
    if matches!(ev.key, Key::Escape) || action.as_deref() == Some("tab.close") {
        s.leave_video(false);
        return true;
    }
    // No other shortcut has anything to work on here.
    if action.is_some() || matches!(ev.key, Key::Tab) {
        return false;
    }
    s.on_page_key_down(ev, tx)
}

pub(crate) fn view(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, square: bool) -> El {
    let scale = cx.env().scale;
    let window = cx.window_size();
    let corner = if square { 0.0 } else { t.radius_window };
    let mut picture = el()
        .key("video-picture")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .a11y_hidden();
    if let Some(surface) = s.video.as_ref().and_then(|video| s.surface_of(video.view)) {
        picture = picture.native_surface(surface, SurfaceFit::Stretch);
    }
    let page = el()
        .key("video-page")
        .role("document")
        .label("Video")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .focusable(true)
        .no_focus_ring()
        .on_layout_tx(on1(move |s: &mut State, rect: [f32; 4], tx: &mut Tx| {
            s.pages_measured(rect, scale, window, tx);
        }))
        .on_pointer_move_local(on1(|s: &mut State, ev: PointerEvent, tx: &mut Tx| {
            s.on_page_pointer_move(ev, tx);
        }))
        .on_hover_change(on1(|s: &mut State, inside: bool, tx: &mut Tx| {
            s.on_page_hover_change(inside, tx);
        }))
        .on_drag(on_drag(
            move |s: &mut State, drag: &mut Drag, tx: &mut Tx| {
                pressed(s, drag, window.1, tx);
            },
        ))
        .on_key(on_key(key))
        .on_key_up(on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
            s.on_page_key_up(ev, tx)
        }))
        .child(picture);
    let root = col()
        .key("window")
        .role("window")
        .label("Picture in picture")
        .w_full()
        .h_full()
        .fill(Color::BLACK)
        .hover_group()
        .child(page)
        .child(bar(t));
    ui::rounded(t, root, corner).clip_rounded(ui::radius(t, corner))
}

/// Over the video while the pointer is in the window.
fn bar(t: &ThemeTokens) -> El {
    let shade = Color::BLACK.alpha(0.55);
    let button = |key: &str, name: &str, icon| IconButton::new(key, name, icon).color(Color::WHITE);
    row()
        .key("video-bar")
        .absolute(0.0, 0.0)
        .w_full()
        .h(TOP)
        .px(8.0)
        .items_center()
        .linear_gradient(PI, [(0.0, shade), (1.0, Color::BLACK.alpha(0.0))])
        .group_opacity(0.0, 1.0)
        .window_drag_only()
        .child(
            button(
                "video-back",
                "Back to the tab",
                &icons::PICTURE_IN_PICTURE_2,
            )
            .build(t, |s, _| s.leave_video(true)),
        )
        .child(ui::grow())
        .child(button("video-close", "Close", &icons::X).build(t, |s, _| s.leave_video(false)))
}

fn pressed(s: &mut State, drag: &mut Drag, height: f32, tx: &mut Tx) {
    let press = s.video.as_ref().map_or(Press::None, |video| video.press);
    let press = match (drag.phase, press) {
        (Phase::Down, _) if drag.y > height - CONTROLS => {
            s.on_page_pointer_drag(drag, tx);
            Press::Page
        }
        (Phase::Down, _) => Press::Window {
            x: drag.x,
            y: drag.y,
            moved: false,
        },
        (_, Press::Page) => {
            s.on_page_pointer_drag(drag, tx);
            press
        }
        (Phase::Move, Press::Window { x, y, moved: false })
            if (drag.x - x).hypot(drag.y - y) > SLOP =>
        {
            tx.drag_window();
            Press::Window { x, y, moved: true }
        }
        (Phase::Up, Press::Window { x, y, moved: false }) if !drag.cancelled() => {
            click(s, x, y);
            Press::None
        }
        _ => press,
    };
    if let Some(video) = &mut s.video {
        video.press = press;
    }
}

/// The page sees a whole click at once, now that it is sure to be one.
fn click(s: &mut State, x: f32, y: f32) {
    let pressed = MouseButtons {
        primary: true,
        ..MouseButtons::default()
    };
    for (kind, held) in [
        (MouseEventType::Down, pressed),
        (MouseEventType::Up, MouseButtons::default()),
    ] {
        let mut event = State::page_mouse_event(
            kind,
            x,
            y,
            MouseButton::Primary,
            held,
            KeyModifiers::default(),
            solene_engine::PointerType::Mouse,
        );
        event.click_count = 1;
        s.send_mouse_to_page(event);
    }
}
