//! The page alone, with the toolbar and the tabs waiting at the window edge.
//! They slide over the page, so it never changes size for them.

use std::time::Duration;

use rune::{El, PointerEvent, Transition, Tx, el};
use solene_core::{SidebarSide, TabsLayout};

use crate::state::{State, TOOLBAR_HEIGHT};
use crate::theme::ThemeTokens;
use crate::ui;

/// How close to an edge the pointer has to rest. The outermost points belong to
/// the strip that resizes the window, see `Strip`, so this reaches past it.
const EDGE: f32 = 12.0;
/// The pointer has to rest: crossing the edge on the way out shows nothing.
const REST: f64 = 0.15;
const LEAVE: f64 = 0.45;
/// Slack around the bars, so a slip of the hand doesn't close them.
const SLACK: f32 = 8.0;

#[derive(Default)]
pub(crate) struct Frameless {
    /// `(x, y, window width)`
    pointer: Option<(f32, f32, f32)>,
    /// The pointer is over something that isn't Solene's.
    left: bool,
    show_at: Option<f64>,
}

/// Rune lays a strip that resizes the window over its edges, with these keys
/// (rune-el `runtime_pods/titlebar/caption.rs` at 46d482a, `EDGES_KEY` and
/// `SERVER_EDGES_KEY`). The window hears nothing of a pointer there, which is
/// where one ends up that goes for an edge.
const STRIPS: [&str; 2] = ["rune-frame-edges", "rune-resize-edges"];

struct Strip {
    top: bool,
    left: bool,
    right: bool,
}

impl Strip {
    fn under_pointer(tx: &Tx) -> Self {
        let over = |parts: &[&str]| {
            STRIPS.iter().any(|frame| {
                parts
                    .iter()
                    .any(|part| tx.is_hovered(&format!("{frame}/{part}")))
            })
        };
        Self {
            top: over(&["n", "nw-x", "nw-y", "ne-x", "ne-y"]),
            left: over(&["w", "nw-y", "sw-y"]),
            right: over(&["e", "ne-y", "se-y"]),
        }
    }
}

impl State {
    /// The pointer came into the window or left it, for its edge or for elsewhere.
    pub(crate) fn frameless_hover(&mut self, inside: bool, tx: &mut Tx) {
        self.parts.page.frameless.left = !inside;
        if self.config.layout.frameless {
            step(self, tx.clock(), tx);
        }
    }

    pub(crate) fn frameless_pointer(&mut self, event: PointerEvent, tx: &mut Tx) {
        if self.config.layout.frameless {
            self.parts.page.frameless.left = false;
            self.parts.page.frameless.pointer = Some((event.x, event.y, event.w));
            step(self, tx.clock(), tx);
        }
    }

    /// Something in the bars is in use.
    fn bars_busy(&self) -> bool {
        if self.parts.tabs.busy() {
            return true;
        }
        let focused = self.focused_key.as_deref();
        self.menu.is_some()
            || self.popover.is_some()
            || self.suggestions_open
            || self.address_focused
            || focused.is_some_and(|key| key.starts_with("tb-") || key == "sidebar-grip")
    }

    /// How far the pointer is from the bars' edges, inside `reach` of one.
    fn at_bars(&self, top: f32, side: f32, tx: &Tx) -> bool {
        let vertical = self.config.layout.tabs == TabsLayout::Vertical;
        let on_left = self.config.layout.sidebar_side == SidebarSide::Left;
        if self.parts.page.frameless.left {
            let strip = Strip::under_pointer(tx);
            return strip.top || (vertical && if on_left { strip.left } else { strip.right });
        }
        let Some((x, y, w)) = self.parts.page.frameless.pointer else {
            return false;
        };
        let from_side = if on_left { x } else { w - x };
        y <= top || (vertical && from_side <= side)
    }
}

fn step(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let wake = |tx: &mut Tx, at: f64| tx.wake_after(Duration::from_secs_f64((at - t).max(0.001)));
    if !s.frameless_revealed {
        s.frameless_hide_at = None;
        if !s.at_bars(EDGE, EDGE, tx) || s.is_page_fullscreen() || s.page_pressed() {
            s.parts.page.frameless.show_at = None;
            return false;
        }
        let at = *s.parts.page.frameless.show_at.get_or_insert(t + REST);
        if t < at {
            wake(tx, at);
            return false;
        }
        s.parts.page.frameless.show_at = None;
        s.frameless_revealed = true;
        tx.animated();
        tx.motion(s.motion().gentle());
        return true;
    }
    let bars = if s.config.layout.tabs == TabsLayout::Horizontal {
        TOOLBAR_HEIGHT + 36.0
    } else {
        TOOLBAR_HEIGHT
    };
    let over = s.at_bars(bars + SLACK, s.effective_sidebar_width() + SLACK, tx);
    // Without a pointer, as with a pen or a script, they stay.
    if over || s.bars_busy() || s.page_size_held() || s.parts.page.frameless.pointer.is_none() {
        s.frameless_hide_at = None;
        return false;
    }
    let at = *s.frameless_hide_at.get_or_insert(t + LEAVE);
    if t < at {
        wake(tx, at);
        return false;
    }
    s.frameless_hide_at = None;
    s.frameless_revealed = false;
    tx.animated();
    tx.motion(s.motion().gentle());
    true
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    s.config.layout.frameless && step(s, t, tx)
}

/// The toolbar and the tabs above the page.
pub(crate) fn chrome(s: &State, t: &ThemeTokens, bar_el: El, tabs: El) -> Vec<El> {
    let shade = if t.dark { 0.5 } else { 0.18 };
    let bar = |key: &str, from: (f32, f32), content: El| {
        el().key(key.to_string())
            .absolute(0.0, 0.0)
            // Over the page there is nothing to shine through.
            .fill(t.window_bg)
            .box_shadow(ui::shadow(4.0, 20.0, -4.0, shade))
            .transition(Transition::offset(from.0, from.1))
            .transition_motion(t.motion.gentle(), t.motion.standard())
            .child(content)
    };
    let top = bar("frameless-top", (0.0, -TOOLBAR_HEIGHT - 24.0), bar_el);
    let side = if s.config.layout.tabs == TabsLayout::Horizontal {
        let away = (0.0, -TOOLBAR_HEIGHT * 2.0 - 48.0);
        bar("frameless-tabs", away, tabs).pin(Some(0.0), Some(TOOLBAR_HEIGHT), Some(0.0), None)
    } else {
        let width = s.effective_sidebar_width() + 24.0;
        let (away, right, left) = match s.config.layout.sidebar_side {
            SidebarSide::Left => (-width, None, Some(0.0)),
            SidebarSide::Right => (width, Some(0.0), None),
        };
        bar("frameless-side", (away, 0.0), tabs).pin(left, Some(TOOLBAR_HEIGHT), right, Some(0.0))
    };
    vec![side, top.w_full()]
}
