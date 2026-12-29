//! Command palette state: filter the shared action list and run the chosen action.

use super::*;
use solene_core::actions::ACTIONS;

#[derive(Default)]
pub(crate) struct PaletteUi {
    pub(crate) open: bool,
    pub(crate) query: TextEdit,
    pub(crate) selected: usize,
    focus_before: Option<String>,
}

impl State {
    pub(crate) fn palette_open(&mut self) -> bool {
        if self.palette.open {
            return false;
        }
        self.menu = None;
        self.close_suggestions();
        self.address_focused = false;
        self.palette.open = true;
        self.palette.query = TextEdit::default();
        self.palette.selected = 0;
        self.palette.focus_before = Some(
            self.focused_key
                .clone()
                .filter(|key| key != "palette-input")
                .unwrap_or_else(|| "page-surface".to_string()),
        );
        self.pending_focus = Some("palette-input".to_string());
        true
    }

    pub(crate) fn palette_close(&mut self) -> bool {
        if !self.palette.open {
            return false;
        }
        self.palette.open = false;
        self.palette.query = TextEdit::default();
        self.palette.selected = 0;
        let focus = self
            .palette
            .focus_before
            .take()
            .unwrap_or_else(|| "page-surface".to_string());
        self.pending_focus = Some(focus);
        true
    }

    pub(crate) fn palette_filtered(&self) -> Vec<&'static solene_core::ActionSpec> {
        let query = self.palette.query.text.trim().to_ascii_lowercase();
        let tokens: Vec<&str> = query.split_whitespace().collect();
        ACTIONS
            .iter()
            .filter(|spec| !matches!(spec.id, "palette.open" | "ui.dismiss"))
            .filter(|spec| crate::parts::toolbar::is_ready(spec.id))
            .filter(|spec| {
                if tokens.is_empty() {
                    return true;
                }
                let label = spec.label.to_ascii_lowercase();
                let id = spec.id.to_ascii_lowercase();
                tokens
                    .iter()
                    .all(|token| label.contains(token) || id.contains(token))
            })
            .collect()
    }

    pub(crate) fn palette_on_typed(&mut self) -> bool {
        self.palette.selected = 0;
        true
    }

    pub(crate) fn palette_move(&mut self, delta: i32) -> bool {
        let count = self.palette_filtered().len();
        if count == 0 {
            return false;
        }
        let current = self.palette.selected.min(count - 1) as i32;
        let next = (current + delta).rem_euclid(count as i32) as usize;
        if next == self.palette.selected {
            return false;
        }
        self.palette.selected = next;
        true
    }

    pub(crate) fn apply_pending_focus(&mut self, tx: &mut Tx) {
        if let Some(key) = self.pending_focus.take() {
            tx.focus(key, true);
        }
    }

    pub(crate) fn palette_run_action(&mut self, action: &str, tx: &mut Tx) -> bool {
        self.palette_close();
        self.apply_pending_focus(tx);
        run_action(self, action, None, tx)
    }

    pub(crate) fn palette_run_selected(&mut self, tx: &mut Tx) -> bool {
        let filtered = self.palette_filtered();
        if filtered.is_empty() {
            return false;
        }
        let index = self.palette.selected.min(filtered.len() - 1);
        let action = filtered[index].id.to_string();
        self.palette_run_action(&action, tx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };

    struct NullEngine;

    impl Engine for NullEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, _command: EngineCommand) -> Result<(), EngineError> {
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            None
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    #[test]
    fn palette_filters_moves_and_restores_focus() {
        let mut state = State::for_test(Box::new(NullEngine));
        state.focused_key = Some("page-surface".to_string());
        assert!(state.palette_open());
        assert_eq!(state.pending_focus.as_deref(), Some("palette-input"));
        assert!(!state.palette_open());

        state.palette.query.text = "settings".to_string();
        let filtered = state.palette_filtered();
        assert!(filtered.iter().any(|spec| spec.id == "settings.open"));
        assert!(filtered.iter().all(|spec| spec.id != "tab.new"));

        state.palette.query.text = "ext".to_string();
        let filtered = state.palette_filtered();
        assert!(filtered.iter().any(|spec| spec.id == "extensions.manage"));
        assert!(filtered.iter().any(|spec| spec.id == "extensions.install"));

        state.palette.query.text.clear();
        let count = state.palette_filtered().len();
        assert!(count > 10);
        assert!(state.palette_move(1));
        assert_eq!(state.palette.selected, 1);
        assert!(state.palette_move(-1));
        assert_eq!(state.palette.selected, 0);
        assert!(state.palette_move(-1));
        assert_eq!(state.palette.selected, count - 1);

        assert!(state.palette_close());
        assert_eq!(state.pending_focus.as_deref(), Some("page-surface"));
        assert!(!state.palette_close());
    }

    #[test]
    fn palette_excludes_loop_and_unimplemented_actions() {
        let state = State::for_test(Box::new(NullEngine));
        let ids: Vec<&str> = state
            .palette_filtered()
            .into_iter()
            .map(|spec| spec.id)
            .collect();
        assert!(!ids.contains(&"palette.open"));
        assert!(!ids.contains(&"ui.dismiss"));
        for action in crate::parts::toolbar::NOT_YET {
            assert!(!ids.contains(action), "{action}");
        }
        assert!(ids.contains(&"settings.open"));
        assert!(ids.contains(&"tab.new"));
    }
}
