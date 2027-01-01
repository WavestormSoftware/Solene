//! Small texts of the page itself: where a link goes, and tooltips.

use std::time::Duration;

use rune::{El, Span, Transition, Tx, col, el, rich, row};
use solene_core::ViewId;

use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, size, sp};

/// Passing over a link shows nothing.
const LINK_WAIT: f64 = 0.35;
/// From one link to the next the text only changes.
const LINK_GRACE: f64 = 0.25;
const TIP_WAIT: f64 = 0.6;
const LINK_CHARS: usize = 72;
const TIP_WIDTH: f32 = 320.0;
/// Around the preview, where the pointer pushes it to the other corner.
const CLEAR: f32 = 48.0;

/// Something that appears after a wait and leaves after a grace period.
#[derive(Default)]
struct Late {
    wanted: Option<(ViewId, String)>,
    since: f64,
    shown: Option<(ViewId, String)>,
}

impl Late {
    fn step(
        &mut self,
        wanted: Option<(ViewId, String)>,
        (wait, grace): (f64, f64),
        t: f64,
        tx: &mut Tx,
    ) -> bool {
        if wanted != self.wanted {
            self.wanted = wanted;
            self.since = t;
        }
        if self.shown == self.wanted {
            return false;
        }
        let rest = match (&self.shown, &self.wanted) {
            // The same place says something else.
            (Some(_), Some(_)) if grace > 0.0 => 0.0,
            (_, None) => grace,
            _ => wait,
        };
        let left = self.since + rest - t;
        if left > 0.0 {
            tx.wake_after(Duration::from_secs_f64(left));
            return false;
        }
        self.shown = self.wanted.clone();
        true
    }
}

#[derive(Default)]
pub(crate) struct Texts {
    link: Late,
    tip: Late,
    /// Where the pointer was when the tooltip came, in its page.
    tip_at: (f32, f32),
    /// The preview sits in the other corner.
    aside: bool,
}

/// For scenes, which have no pointer that rests on a link.
pub(super) fn show_now(s: &mut State, view: ViewId, url: &str) {
    let link = Some((view, url.to_string()));
    s.page_mut(view).hovered_link = Some(url.to_string());
    let late = &mut s.parts.page.texts.link;
    (late.wanted, late.shown) = (link.clone(), link);
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let quiet = s.parts.page.scroller.is_some();
    // One of Solene's own pages can be in front of the page under the pointer.
    let view = s
        .pointed_view()
        .filter(|view| !quiet && s.visible_views().contains(view));
    let link = view
        .filter(|_| s.config.on("pages.link_preview"))
        .and_then(|view| Some((view, s.page(view)?.hovered_link.clone()?)))
        .filter(|(_, url)| !url.is_empty());
    let tip = view
        .and_then(|view| Some((view, s.page(view)?.tooltip.clone()?)))
        .filter(|(_, text)| !text.trim().is_empty());
    let pointer = s.page_pointer();
    let aside = view.and_then(|view| s.page_rect(view)).is_some_and(|rect| {
        // Once aside it stays until the pointer is well away.
        let clear = if s.parts.page.texts.aside {
            CLEAR * 1.5
        } else {
            CLEAR
        };
        pointer.1 > rect[3] - clear && pointer.0 < rect[2] * 0.6
    });
    let texts = &mut s.parts.page.texts;
    let mut changed = texts.link.step(link, (LINK_WAIT, LINK_GRACE), t, tx);
    if texts.tip.step(tip, (TIP_WAIT, 0.0), t, tx) {
        texts.tip_at = pointer;
        changed = true;
    }
    if texts.aside != aside {
        texts.aside = aside;
        changed |= texts.link.shown.is_some();
    }
    changed
}

/// Cut the middle out: the start says whose it is, the end what it is.
pub(super) fn shorten(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.to_string();
    }
    let keep = most.saturating_sub(1);
    let head = keep * 3 / 5;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - (keep - head)).collect();
    format!("{start}…{end}")
}

/// `(before the host, host, after it)`. The host is never cut.
pub(super) fn parts(url: &str) -> (String, String, String) {
    let Some((scheme, rest)) = url.split_once("://") else {
        return (shorten(url, LINK_CHARS), String::new(), String::new());
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(end);
    // What stands before an @ can pretend to be the host.
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let before = if matches!(scheme, "https" | "http") && host == authority {
        String::new()
    } else {
        format!("{scheme}://")
    };
    let path = if path == "/" { "" } else { path };
    let room = LINK_CHARS.saturating_sub(host.chars().count()).max(16);
    (before, host.to_string(), shorten(path, room))
}

pub(super) fn overlays(s: &State, t: &ThemeTokens) -> Vec<El> {
    let texts = &s.parts.page.texts;
    let mut all = Vec::new();
    if let Some((view, url)) = &texts.link.shown
        && let Some(rect) = s.page_rect(*view)
    {
        all.push(preview(t, url, rect, texts.aside));
    }
    if let Some((view, text)) = &texts.tip.shown
        && let Some(rect) = s.page_rect(*view)
    {
        all.push(tooltip(t, text, rect, texts.tip_at));
    }
    all
}

fn fade(t: &ThemeTokens, element: El) -> El {
    element
        .transition(Transition::opacity())
        .transition_motion(t.motion.quick(), t.motion.quick())
}

fn preview(t: &ThemeTokens, url: &str, [x, y, w, h]: [f32; 4], aside: bool) -> El {
    let url = solene_services::extension_url::shown(url);
    let (before, host, after) = parts(&url);
    let (from, to) = (before.len(), before.len() + host.len());
    let line = rich(
        format!("{before}{host}{after}"),
        vec![Span::new(from, to).weight(MEDIUM).color(t.text)],
    )
    .font(ui::font(t, size::SMALL, REGULAR))
    .color(t.text_secondary);
    let pill = row()
        .h(26.0)
        .max_w((w - 16.0).max(80.0))
        .px(sp(t, 10.0))
        .center_y()
        .role("status")
        .label(format!("Link to {url}"))
        .child(line.truncate().min_w(0.0).a11y_hidden());
    let pill = ui::rounded(t, pill.fill(t.raised), t.radius_card - 2.0);
    let pill = ui::ring(t, pill)
        .key(if aside {
            "link-preview-aside"
        } else {
            "link-preview"
        })
        .box_shadow(ui::shadow(2.0, 8.0, 0.0, 0.10));
    let mut place = row()
        .key("link-preview-place")
        .absolute(x, y + h - 26.0 - 8.0)
        .w(w)
        .px(8.0)
        .inert();
    if aside {
        place = place.child(ui::grow());
    }
    place.child(fade(t, pill))
}

fn tooltip(t: &ThemeTokens, text: &str, [x, y, w, h]: [f32; 4], (px, py): (f32, f32)) -> El {
    let text = shorten(text.trim(), 400);
    // Below the pointer, or above it near the bottom.
    let above = py > h - 72.0;
    let left = (x + px).min(x + w - TIP_WIDTH - 8.0).max(x + 8.0);
    let bubble = row()
        .max_w(TIP_WIDTH)
        .px(sp(t, 10.0))
        .py(sp(t, 6.0))
        .role("tooltip")
        .label(text.clone())
        .child(
            ui::plain(t, text, size::SMALL, REGULAR, t.text)
                .wrap()
                .a11y_hidden(),
        );
    let bubble = ui::rounded(t, bubble.fill(t.raised), t.radius_card - 2.0);
    let bubble = ui::ring(t, bubble)
        .key("page-tooltip")
        .box_shadow(ui::shadow(4.0, 14.0, -2.0, 0.16));
    let place = col().key("page-tooltip-place").inert();
    if above {
        let bottom = y + py - 10.0;
        return place
            .absolute(left, 0.0)
            .h(bottom.max(0.0))
            .child(el().grow(1.0))
            .child(fade(t, bubble));
    }
    place.absolute(left, y + py + 20.0).child(fade(t, bubble))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_addresses_lose_their_middle_and_keep_the_host() {
        let long = format!("https://example.org/{}/last-part", "a".repeat(200));
        let (before, host, after) = parts(&long);
        assert_eq!((before.as_str(), host.as_str()), ("", "example.org"));
        assert!(after.starts_with("/aaa") && after.ends_with("/last-part"));
        assert!(after.contains('…') && after.chars().count() < LINK_CHARS);
        assert_eq!(shorten("åéîø", 3), "å…ø");
    }

    #[test]
    fn a_name_before_the_at_sign_is_not_the_host() {
        let (before, host, after) = parts("https://bank.example@evil.example/login");
        assert_eq!(
            (before.as_str(), host.as_str()),
            ("https://", "evil.example")
        );
        assert_eq!(after, "/login");
        assert_eq!(parts("mailto:me@example.org").0, "mailto:me@example.org");
    }
}
