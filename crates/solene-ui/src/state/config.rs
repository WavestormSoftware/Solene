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
    /// Follow the transparency setting. The view keeps its solid colours until
    /// the window really is see-through.
    pub(super) fn sync_transparency(&mut self, tx: &mut Tx) {
        let wanted = self.theme_tokens(true).shell_alpha < 1.0;
        if wanted != self.asked_see_through {
            self.asked_see_through = wanted;
            tx.set_window_transparent(wanted);
            tx.set_window_backdrop(if wanted {
                rune::WindowBackdrop::Blur
            } else {
                rune::WindowBackdrop::None
            });
        }
        self.see_through = wanted;
    }

    /// The theme with the window settings applied.
    pub(crate) fn tokens(&self, system_dark: bool) -> ThemeTokens {
        let mut tokens = self.theme_tokens(system_dark);
        tokens.motion = crate::theme::Motion::from_setting(&self.config.text("appearance.motion"));
        // A theme file decides for itself.
        if tokens.shell_alpha >= 1.0 {
            let amount = self.config.int("appearance.transparency_amount") as f32;
            tokens.shell_alpha = match self.config.text("appearance.transparency").as_str() {
                "subtle" => crate::theme::shell_alpha(amount * 0.5),
                "strong" => crate::theme::shell_alpha(40.0 + amount * 0.6),
                _ => 1.0,
            };
        }
        if !self.see_through {
            tokens.solid();
        }
        tokens.secure_labels();
        tokens
    }

    fn theme_tokens(&self, system_dark: bool) -> ThemeTokens {
        let mode = self.config.appearance.mode;
        let accent = self.config.appearance.accent.as_str();
        let theme_name = self.config.appearance.theme.as_str();
        if !crate::theme::is_builtin_theme(theme_name)
            && let Some(cached) = &self.settings.custom_theme
            && cached.name == theme_name
        {
            match &cached.result {
                super::CustomThemeResult::Ok(file) => {
                    return crate::theme::resolve_custom_theme(
                        theme_name,
                        file,
                        mode,
                        system_dark,
                        accent,
                    );
                }
                super::CustomThemeResult::Err(_) => {
                    if let Some(last_good) = &cached.last_good {
                        return crate::theme::resolve_custom_theme(
                            theme_name,
                            last_good,
                            mode,
                            system_dark,
                            accent,
                        );
                    }
                    let mut tokens = crate::theme::fallback_theme(mode, system_dark);
                    tokens.apply_accent(accent);
                    return tokens;
                }
            }
        }
        if crate::theme::is_builtin_theme(theme_name) {
            let mut tokens = crate::theme::resolve_theme_with_dir(
                theme_name,
                mode,
                system_dark,
                &self.config_store.themes_dir(),
            );
            tokens.apply_accent(accent);
            tokens
        } else {
            match crate::theme::resolve_theme_detailed(
                theme_name,
                mode,
                system_dark,
                &self.config_store.themes_dir(),
                accent,
            ) {
                Ok(tokens) => tokens,
                Err(_) => {
                    let mut tokens = crate::theme::fallback_theme(mode, system_dark);
                    tokens.apply_accent(accent);
                    tokens
                }
            }
        }
    }

    pub(crate) fn set_theme_override(&mut self, theme: &str) {
        self.config.appearance.theme = theme.to_string();
        self.applied_appearance = (
            self.config.appearance.mode,
            theme.eq_ignore_ascii_case("wavestorm"),
        );
        let _ = self.refresh_theme();
    }

    pub(crate) fn apply_config_reload(&mut self, result: ReloadResult) -> bool {
        match result {
            ReloadResult::Unchanged => {
                // Keep the banner if an earlier failed parse is still on disk.
                let store_error = self.config_store.last_error().cloned();
                let mut changed = if store_error != self.config_error && store_error.is_some() {
                    self.config_error = store_error;
                    true
                } else {
                    false
                };
                changed |= self.refresh_theme();
                changed
            }
            ReloadResult::Reloaded => {
                let was_frameless = self.config.layout.frameless;
                self.config = self.config_store.config().clone();
                self.config_error = None;
                self.settings.error = None;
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
                let _ = self.refresh_theme();
                let _ = self.refresh_custom_themes();
                true
            }
            ReloadResult::Failed(error) => {
                let mut changed = false;
                if self.config != *self.config_store.config() {
                    let was_frameless = self.config.layout.frameless;
                    self.config = self.config_store.config().clone();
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
                    let _ = self.refresh_custom_themes();
                    changed = true;
                }
                if self.config_error.as_ref() != Some(&error) {
                    self.config_error = Some(error);
                    changed = true;
                }
                changed |= self.refresh_theme();
                changed
            }
        }
    }
}
