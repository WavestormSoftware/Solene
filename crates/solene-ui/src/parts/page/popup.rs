//! The window that an extension opens for one page, such as the question which
//! passkey to use. A bar to move and close it, and the page.

use rune::{Cx, El, row};
use solene_services::extension_url;

use crate::icons;
use crate::parts::toolbar::window_buttons::{self, WindowButton};
use crate::shell::Shell;
use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui;

const HEIGHT: f32 = 38.0;

/// The shortcuts that have something to work on here.
pub(crate) fn knows(action: &str) -> bool {
    let (family, _) = action.split_once('.').unwrap_or((action, ""));
    matches!(family, "page" | "find" | "zoom" | "edit" | "ui")
        || matches!(
            action,
            "dismiss" | "window.close" | "window.fullscreen" | "window.quit"
        )
}

/// Says whose page it is. The title of a page could claim to be another site,
/// so a website shows its address instead.
pub(crate) fn bar(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let url = s.browser.active_tab().map_or("", |tab| tab.url.as_str());
    let of_extension = extension_url::shown(url) != url;
    let (icon, name) = if of_extension || url.is_empty() {
        (&icons::PUZZLE, s.opened_by().unwrap_or("Extension").into())
    } else if url.starts_with("https://") {
        (&icons::LOCK, host_of_url(url))
    } else {
        (&icons::GLOBE, url.to_string())
    };
    let sides = window_buttons::sides(cx);
    let close = |side: &[WindowButton]| {
        side.contains(&WindowButton::Close)
            .then(|| window_buttons::build(t, WindowButton::Close, false))
    };
    let mut bar = row()
        .key("popup-bar")
        .role("toolbar")
        .label("Window")
        .w_full()
        .h(HEIGHT)
        .center_y()
        .gap(8.0)
        .pl(12.0)
        .pr(6.0)
        .window_drag()
        .children(close(&sides.0))
        .child(ui::glyph(icon, 14.0, t.tab_text_muted))
        .child(
            ui::plain(t, name, 13.0, 500.0, t.tab_text)
                .key("popup-name")
                .min_w(0.0)
                .grow(1.0)
                .truncate(),
        )
        .children(close(&sides.1));
    if let Some(fill) = t.shell_part(t.toolbar_bg) {
        bar = bar.fill(fill);
    }
    bar
}
