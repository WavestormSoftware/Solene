//! The top bar: navigation, the address field with its suggestions, window
//! buttons and the main menu.
//!
//! - `plan`: what fits, and what moves into the main menu.
//! - `buttons`, `window_buttons`: the controls. [`BUTTONS`] lists every name a
//!   config can use.
//! - `address`: the field and the panel under the lock; `edit`: typing in it.
//! - `omnibox`: suggestions for any address field. The start page uses it too.
//! - `menus`: main menu, extensions, your data, pages behind and ahead.
//! - `banner`: a settings file or theme with a mistake.

mod address;
mod banner;
pub(crate) use banner::HEIGHT as BANNER_HEIGHT;
mod buttons;
mod edit;
mod menus;
#[allow(unused)]
pub(crate) mod omnibox;
mod plan;
mod scenes;
#[cfg(test)]
mod tests;
mod window_buttons;

use rune::{Cx, El, Tx, col, row};
use solene_core::Place;
use solene_engine::EngineEvent;
use solene_services::omnibox::{Completion, Suggestion};

use crate::shell::{Ask, Open, Shell};
use crate::state::{MenuKind, State, TOOLBAR_HEIGHT};
use crate::theme::ThemeTokens;
use crate::ui;

pub(crate) use buttons::{BUTTONS, button_is_ready, button_picture};
pub(crate) use scenes::SCENES;
pub(crate) use window_buttons::follow_desktop;

/// The popover under the lock, by its key in `State::popover`.
pub(crate) const SITE: &str = "site-controls";
const ADDRESS_MENU: &str = "address-menu";

/// Actions that no part carries out yet. Their menu items and buttons stay
/// away. Take a name out of this list once its part handles it.
pub(crate) const NOT_YET: &[&str] = &[];

pub(crate) fn is_ready(action: &str) -> bool {
    !NOT_YET.contains(&action)
}

#[derive(Default)]
pub(crate) struct Ui {
    /// What the user typed. The field can show more: the completed address, or
    /// where the chosen suggestion leads.
    typed: String,
    rows: Vec<Suggestion>,
    completion: Option<Completion>,
    /// The last key took text away.
    removing: bool,
    /// The main menu shows its second page.
    pub(crate) more: bool,
    /// The pages in the back or forward menu.
    places: Vec<Place>,
    /// The field takes its larger width. It follows the focus once the
    /// button is up: what happens during a press is drawn without motion.
    wide: bool,
    /// The mouse button is down in the field.
    held: bool,
    /// Where the address field was right-clicked.
    menu_at: (f32, f32),
}

pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
    match action {
        "address.focus" => s.focus_address(tx),
        "address.search" => s.search_the_web(tx),
        "address.copy" => s.copy_address(tx),
        "address.paste_go" => s.address_paste(tx, true),
        "menu.site" => {
            s.reveal_toolbar();
            if s.shows_web() {
                s.toggle_popover(SITE, tx);
                crate::parts::site::opened(s);
            }
        }
        "page.home" => {
            let home = s.config.text("general.homepage");
            s.navigate_active(home.trim());
        }
        "window.new" => s.ask(Ask::Window(Open::Empty)),
        "window.close" => tx.close_window(),
        "diagnostics.open" => s.navigate_active("solene://diagnostics"),
        _ => return false,
    }
    true
}

pub(crate) fn event(_s: &mut State, _event: &EngineEvent) -> bool {
    false
}

pub(crate) fn poll(s: &mut State, _t: f64, tx: &mut Tx) -> bool {
    if s.parts.toolbar.wide == s.address_focused {
        return false;
    }
    if s.parts.toolbar.held {
        return false;
    }
    s.parts.toolbar.wide = s.address_focused;
    tx.animated();
    tx.motion(s.motion().gentle());
    true
}

pub(crate) fn page(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>, _path: &str) -> Option<El> {
    None
}

pub(crate) fn overlays(_s: &State, _t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Vec<El> {
    Vec::new()
}

/// Everything above the page: the bar itself and what is wrong with the
/// settings, if anything.
pub(crate) fn view(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let (width, _) = cx.window_size();
    let sides = window_buttons::sides(cx);
    let maximized = cx.is_maximized();
    let frame = plan::Frame::new(width, cx.chrome_insets(), &sides);
    let plan = plan::plan(s, t, &frame);
    let group = |items: &[plan::Item]| {
        row().gap(plan::GAP).center_y().pr(plan::GAP).children(
            items
                .iter()
                .filter_map(|item| buttons::build(s, t, item, plan.roomy, &plan.hidden))
                .collect::<Vec<_>>(),
        )
    };
    let controls = |side: &[window_buttons::WindowButton]| {
        row().gap(plan::GAP).center_y().children(
            side.iter()
                .map(|button| window_buttons::build(t, *button, maximized)),
        )
    };
    // The whole bar moves the window. Controls keep their own presses.
    let mut bar = row()
        .key("toolbar")
        .role("toolbar")
        .label("Toolbar")
        .w_full()
        .h(TOOLBAR_HEIGHT)
        .center_y()
        .window_drag()
        .pl(plan.pad_left)
        .pr(plan.pad_right);
    if let Some(fill) = t.shell_part(t.toolbar_bg) {
        bar = bar.fill(fill);
    }
    if !sides.0.is_empty() {
        bar = bar.child(controls(&sides.0).pr(10.0));
    }
    bar = bar
        .child(group(&plan.left))
        .child(rune::el().w(plan.before))
        .child(
            row()
                .w(plan.slot)
                .center()
                .child(address::field(s, t, cx, plan.address)),
        )
        .child(ui::grow())
        .child(group(&plan.right));
    if !sides.1.is_empty() {
        bar = bar.child(controls(&sides.1).pl(6.0));
    }
    // A shortcut can open a menu whose button isn't on the bar.
    if let Some(kind) = s.menu {
        let on_bar = |kind: MenuKind| {
            let shown = |item: &plan::Item| buttons::menu_of(item) == Some(kind);
            plan.left.iter().chain(&plan.right).any(shown)
        };
        if !on_bar(kind) {
            let anchor = if on_bar(MenuKind::Main) {
                MenuKind::Main.trigger_key()
            } else {
                "toolbar"
            };
            bar = bar.portal(ui::ROOT, menus::panel(s, t, kind, &plan.hidden, anchor));
        }
    }
    col()
        .w_full()
        .child(bar)
        .children(banner::banners(s, t, width))
        .children(crate::parts::extras::strip(s, t, width))
}

/// How much height [`view`] takes, for what is placed by window coordinates.
pub(crate) fn height(s: &State) -> f32 {
    let banners = usize::from(s.config_error.is_some())
        + usize::from(s.theme_error.is_some())
        + usize::from(crate::parts::extras::has_strip(s));
    TOOLBAR_HEIGHT + banners as f32 * banner::HEIGHT
}
