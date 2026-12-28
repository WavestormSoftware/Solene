#![allow(unused_imports)]
//! Config reload, colour scheme and theme selection.

use super::*;

pub(crate) fn color_scheme_for(mode: AppearanceMode) -> ColorScheme {
    match mode {
        AppearanceMode::System => ColorScheme::System,
        AppearanceMode::Light => ColorScheme::Light,
        AppearanceMode::Dark => ColorScheme::Dark,
    }
}

pub(crate) fn desired_color_scheme(config: &Config) -> ColorScheme {
    if config.appearance.theme.eq_ignore_ascii_case("wavestorm") {
        ColorScheme::Dark
    } else {
        color_scheme_for(config.appearance.mode)
    }
}

impl State {
    pub(crate) fn tokens(&self, system_dark: bool) -> ThemeTokens {
        resolve_theme(
            &self.config.appearance.theme,
            self.config.appearance.mode,
            system_dark,
        )
    }

    pub(crate) fn set_theme_override(&mut self, theme: &str) {
        self.config.appearance.theme = theme.to_string();
        self.applied_appearance = (
            self.config.appearance.mode,
            theme.eq_ignore_ascii_case("wavestorm"),
        );
    }

    pub(crate) fn apply_config_reload(&mut self, result: ReloadResult) -> bool {
        match result {
            ReloadResult::Unchanged => {
                // Keep the banner if an earlier failed parse is still on disk.
                let store_error = self.config_store.last_error().cloned();
                if store_error != self.config_error && store_error.is_some() {
                    self.config_error = store_error;
                    true
                } else {
                    false
                }
            }
            ReloadResult::Reloaded => {
                let was_frameless = self.config.layout.frameless;
                self.config = self.config_store.config().clone();
                self.config_error = None;
                self.sidebar_width_override = None;
                if was_frameless != self.config.layout.frameless {
                    self.frameless_revealed = !self.config.layout.frameless;
                    self.frameless_hide_at = None;
                }
                if !self.address_focused && !self.suggestions_open {
                    self.last_address_sig = None;
                    self.refresh_address_if_idle();
                }
                let _ = self.sync_search_engine();
                true
            }
            ReloadResult::Failed(error) => {
                if self.config_error.as_ref() == Some(&error) {
                    false
                } else {
                    self.config_error = Some(error);
                    true
                }
            }
        }
    }
}
