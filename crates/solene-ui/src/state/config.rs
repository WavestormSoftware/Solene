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

/// The window is on X11, where nothing blurs what lies behind it.
pub(crate) fn is_x11() -> bool {
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    set("DISPLAY") && !set("WAYLAND_DISPLAY")
}

impl State {
    /// Follow the transparency setting. The view keeps its solid colours until
    /// the window really is see-through.
    pub(crate) fn sync_transparency(&mut self, tx: &mut Tx) -> bool {
        let wanted = self.wanted_alpha(&self.theme_tokens(true)) < 1.0;
        if wanted != self.asked_see_through {
            self.asked_see_through = wanted;
            tx.set_window_transparent(wanted);
            tx.set_window_backdrop(if wanted {
                rune::WindowBackdrop::Blur
            } else {
                rune::WindowBackdrop::None
            });
        }
        std::mem::replace(&mut self.see_through, wanted) != wanted
    }

    /// How solid the shell should be. A theme file decides for itself.
    fn wanted_alpha(&self, theme: &ThemeTokens) -> f32 {
        if theme.shell_alpha < 1.0 {
            return theme.shell_alpha;
        }
        let amount = self.config.int("appearance.transparency_amount") as f32;
        match self.config.text("appearance.transparency").as_str() {
            "subtle" => crate::theme::shell_alpha(amount * 0.5),
            "strong" => crate::theme::shell_alpha(40.0 + amount * 0.6),
            _ => 1.0,
        }
    }

    /// The theme with the window settings applied.
    pub(crate) fn tokens(&self, system_dark: bool) -> ThemeTokens {
        let mut tokens = self.theme_tokens(system_dark);
        tokens.motion = crate::theme::Motion::from_setting(&self.config.text("appearance.motion"));
        tokens.shell_alpha = self.wanted_alpha(&tokens);
        if !self.see_through {
            tokens.solid();
        }
        tokens.secure_labels();
        tokens
    }

    /// The theme on a dark ground, for controls that lie on a picture.
    pub(crate) fn dark_tokens(&self, t: &ThemeTokens) -> ThemeTokens {
        if t.dark {
            return t.clone();
        }
        let mut dark = ThemeTokens {
            square: t.square,
            uppercase_mono: t.uppercase_mono,
            spacing: t.spacing,
            radius_window: t.radius_window,
            radius_card: t.radius_card,
            radius_tab: t.radius_tab,
            radius_address: t.radius_address,
            radius_button: t.radius_button,
            font_sans: t.font_sans.clone(),
            font_mono: t.font_mono.clone(),
            motion: t.motion,
            ..ThemeTokens::neutral_dark()
        };
        dark.apply_accent(&self.config.appearance.accent);
        dark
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
