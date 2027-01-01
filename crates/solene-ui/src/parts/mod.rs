//! The browser's features. Each part owns its state, screens, actions and
//! scenes, and offers the same functions to the rest:
//!
//! - `Ui`: its state, at `state.parts.<name>`.
//! - `action`: runs a named action. `true` when it was this part's.
//! - `event`: sees every engine event before the common handling. `true` when
//!   the view has to be drawn again; the event goes on either way.
//! - `poll`: work on a clock. Ask for the next wake-up with `tx.wake_after`.
//! - `page`: one of Solene's own pages, by the part after `solene://`.
//! - `overlays`: what floats above the window. The last part is on top.
//! - `SCENES`: states of the window for snapshots.

pub(crate) mod downloads;
pub(crate) mod extras;
pub(crate) mod library;
pub(crate) mod page;
pub(crate) mod passwords;
pub(crate) mod privacy;
pub(crate) mod settings;
pub(crate) mod site;
pub(crate) mod start;
pub(crate) mod tabs;
pub(crate) mod toolbar;
pub(crate) mod tools;
pub(crate) mod updates;

use rune::{Cx, El, Tx};
use solene_engine::EngineEvent;

use crate::shell::Shell;
use crate::state::{SceneEntry, State};
use crate::theme::ThemeTokens;

macro_rules! parts {
    ($($name:ident),+ $(,)?) => {
        #[derive(Default)]
        pub(crate) struct Parts {
            $(pub(crate) $name: $name::Ui,)+
        }

        pub(crate) fn action(s: &mut State, action: &str, tx: &mut Tx) -> bool {
            $($name::action(s, action, tx))||+
        }

        pub(crate) fn event(s: &mut State, event: &EngineEvent) -> bool {
            let mut changed = false;
            $(changed |= $name::event(s, event);)+
            changed
        }

        pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
            let mut changed = false;
            $(changed |= $name::poll(s, t, tx);)+
            changed
        }

        pub(crate) fn page(
            s: &State,
            t: &ThemeTokens,
            cx: &mut Cx<Shell>,
            path: &str,
        ) -> Option<El> {
            None$(.or_else(|| $name::page(s, t, cx, path)))+
        }

        pub(crate) fn overlays(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> Vec<El> {
            let mut all = Vec::new();
            $(all.extend($name::overlays(s, t, cx));)+
            all
        }

        pub(crate) fn scenes() -> impl Iterator<Item = &'static SceneEntry> {
            std::iter::empty()$(.chain($name::SCENES))+
        }
    };
}

// The order is the order of the layers.
parts!(
    toolbar, tabs, page, tools, start, settings, library, downloads, site, passwords, privacy,
    extras, updates
);
