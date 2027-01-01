//! Minimize, maximize and close, on the side and in the order the desktop
//! puts them.

use std::sync::{OnceLock, PoisonError, RwLock};

use rune::{Cx, El, Tx, Waker, WindowActions};

use crate::icons;
use crate::shell::{Shell, on};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowButton {
    Minimize,
    Maximize,
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Layout {
    left: Vec<WindowButton>,
    right: Vec<WindowButton>,
}

impl Default for Layout {
    fn default() -> Self {
        Self::parse(":minimize,maximize,close")
    }
}

impl Layout {
    /// `appmenu:minimize,close`, as GNOME writes it. Names we don't have, such
    /// as `icon` or `spacer`, are left out.
    fn parse(text: &str) -> Self {
        let side = |names: &str| {
            let mut found = Vec::new();
            for name in names.split(',') {
                let button = match name.trim() {
                    "minimize" => WindowButton::Minimize,
                    "maximize" => WindowButton::Maximize,
                    "close" => WindowButton::Close,
                    _ => continue,
                };
                if !found.contains(&button) {
                    found.push(button);
                }
            }
            found
        };
        let (left, right) = text.split_once(':').unwrap_or((text, ""));
        let left = side(left);
        let mut right = side(right);
        right.retain(|button| !left.contains(button));
        Self { left, right }
    }
}

/// The desktop has one layout for all windows. `None` until it answers.
static LAYOUT: RwLock<Option<Layout>> = RwLock::new(None);

/// Follow the desktop's setting for as long as the app runs. Snapshots keep
/// the usual layout, so they look the same on every desktop.
pub(crate) fn follow_desktop(waker: Waker) {
    static WATCH: OnceLock<rune::DesktopSettingWatch> = OnceLock::new();
    if cfg!(test) || std::env::args().any(|arg| arg.starts_with("--snap")) {
        return;
    }
    WATCH.get_or_init(|| {
        rune::desktop_setting(
            "org.gnome.desktop.wm.preferences",
            "button-layout",
            move |value| {
                let layout = value.as_str().map(Layout::parse);
                *LAYOUT.write().unwrap_or_else(PoisonError::into_inner) = layout;
                waker();
            },
        )
    });
}

/// What to draw on the left and on the right.
pub(super) fn sides(cx: &Cx<Shell>) -> (Vec<WindowButton>, Vec<WindowButton>) {
    if cx.is_full_screen() {
        return Default::default();
    }
    let layout = LAYOUT
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
        .unwrap_or_default();
    allowed(layout, &cx.window_actions())
}

fn allowed(layout: Layout, can: &WindowActions) -> (Vec<WindowButton>, Vec<WindowButton>) {
    let keep = |mut side: Vec<WindowButton>| {
        side.retain(|button| match button {
            WindowButton::Minimize => can.minimize != Some(false),
            WindowButton::Maximize => can.maximize != Some(false),
            WindowButton::Close => can.close != Some(false),
        });
        side
    };
    (keep(layout.left), keep(layout.right))
}

pub(super) fn build(t: &ThemeTokens, button: WindowButton, maximized: bool) -> El {
    match button {
        WindowButton::Minimize => IconButton::new("tb-minimize", "Minimize", &icons::MINUS)
            .on_shell(true)
            .build(t, |_, tx| tx.minimize()),
        WindowButton::Maximize => {
            let (name, icon) = if maximized {
                ("Restore", &icons::RESTORE)
            } else {
                ("Maximize", &icons::SQUARE)
            };
            let base = control(t, "tb-maximize", name)
                .hover(t.control_hover)
                .press(t.control_pressed)
                .on_press(on(|_: &mut State, tx: &mut Tx| tx.toggle_maximized()));
            // The drawn square fills its box, so it needs to be smaller than
            // the other two to look the same size.
            ui::tooltip(
                t,
                base.child(ui::glyph(icon, 13.0, t.tab_text_muted)),
                name.to_string(),
                None,
                rune::Side::Bottom,
            )
        }
        WindowButton::Close => {
            let ink = if t.dark {
                t.accent_text
            } else {
                rune::Color::WHITE
            };
            let base = control(t, "tb-close", "Close")
                .hover_group()
                .hover(t.danger)
                .press(crate::theme::blend(
                    rune::Color::BLACK.alpha(0.16),
                    t.danger,
                ))
                .on_press(on(|s: &mut State, tx: &mut Tx| {
                    crate::state::run_action(s, "window.close", None, tx);
                }));
            ui::tooltip(
                t,
                base.child(ui::glyph(&icons::X, ui::ICON, t.tab_text_muted).group_color(ink)),
                "Close".to_string(),
                None,
                rune::Side::Bottom,
            )
        }
    }
}

fn control(t: &ThemeTokens, key: &str, name: &str) -> El {
    let base = rune::el()
        .key(key.to_string())
        .role("button")
        .label(name.to_string())
        .size(ui::CONTROL, ui::CONTROL)
        .center()
        .focusable(true)
        .press_on_return()
        .press_scale(0.94);
    ui::rounded(t, base, t.radius_button)
}

#[cfg(test)]
mod tests {
    use super::WindowButton::*;
    use super::*;

    #[test]
    fn only_the_named_buttons_on_the_named_side() {
        assert_eq!(
            Layout::parse("appmenu:minimize,maximize,close"),
            Layout::default()
        );
        let left = Layout::parse("close,minimize,maximize:");
        assert_eq!(left.left, [Close, Minimize, Maximize]);
        assert!(left.right.is_empty());
        let gnome = Layout::parse("icon:close,spacer,close");
        assert!(gnome.left.is_empty());
        assert_eq!(gnome.right, [Close]);
        assert_eq!(Layout::parse(":"), Layout::parse(""));
    }

    #[test]
    fn a_window_manager_that_cannot_minimize_gets_no_button_for_it() {
        let mut can = WindowActions::default();
        can.minimize = Some(false);
        let (_, right) = allowed(Layout::default(), &can);
        assert_eq!(right, [Maximize, Close]);
    }
}
