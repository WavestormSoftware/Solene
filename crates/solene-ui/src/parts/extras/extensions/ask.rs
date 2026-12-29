//! "Add this extension?" and "Allow these permissions?". Both start on no.

use rune::{El, ScrollSpec, Tx, col, row};

use super::manager::permissions;
use crate::icons;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, Tone, size, sp};

pub(super) fn view(s: &State, t: &ThemeTokens) -> Option<El> {
    if s.extensions.permission_prompt.is_some() {
        permission(s, t)
    } else {
        install(s, t)
    }
}

fn or<'a>(text: &'a str, other: &'a str) -> &'a str {
    let text = text.trim();
    if text.is_empty() { other } else { text }
}

fn body(t: &ThemeTokens, key: &str) -> El {
    col()
        .key(format!("{key}-body"))
        .w_full()
        .max_h(400.0)
        .gap(sp(t, 12.0))
        .scroll(ScrollSpec::default())
}

fn text(t: &ThemeTokens, value: &str) -> El {
    ui::dialog_text(t, value.to_string())
}

fn warning(t: &ThemeTokens, key: &str, value: &str) -> El {
    let card = row()
        .key(key.to_string())
        .role("alert")
        .label(value.to_string())
        .w_full()
        .padding(sp(t, 12.0))
        .gap(sp(t, 10.0))
        .fill(t.danger.alpha(0.12))
        .child(ui::glyph(&icons::TRIANGLE_ALERT, ui::ICON, t.danger))
        .child(
            ui::plain(t, value, size::BODY, REGULAR, t.text)
                .wrap()
                .grow(1.0)
                .min_w(0.0)
                .a11y_hidden(),
        );
    ui::rounded(t, card, t.radius_button)
}

fn install(s: &State, t: &ThemeTokens) -> Option<El> {
    let prompt = s.extensions.install_prompt.as_ref()?;
    let title = or(&prompt.title, "Install extension");
    let mut body = body(t, "ext-install");
    if !prompt.version_line.trim().is_empty() {
        body = body.child(
            ui::plain(
                t,
                prompt.version_line.clone(),
                size::SMALL,
                MEDIUM,
                t.text_muted,
            )
            .key("ext-install-version"),
        );
    }
    if !prompt.is_signed {
        body = body.child(warning(
            t,
            "ext-install-unsigned-warning",
            "Nobody signed this extension. Only add it if you trust where it came from.",
        ));
    }
    // The engine says the same about an unsigned one, in its own words.
    let said = !prompt.is_signed && prompt.notice.contains("unsigned");
    if !prompt.notice.trim().is_empty() && !said {
        let harmless = prompt.is_signed && !prompt.notice.contains("saved data");
        body = body.child(if harmless {
            text(t, &prompt.notice).key("ext-install-notice")
        } else {
            warning(t, "ext-install-notice", &prompt.notice)
        });
    }
    if prompt.is_reapproval {
        body = body.child(text(t, "This extension wants more than before."));
    }
    if prompt.replaces_folder_copy {
        body = body.child(text(
            t,
            "This replaces the unpacked copy of this extension.",
        ));
    }
    if !prompt.intro.trim().is_empty() {
        body = body.child(text(t, &prompt.intro));
    }
    if !prompt.groups.is_empty() {
        body = body.child(permissions(t, "ext-install-permissions", &prompt.groups));
    }
    if let Some(kept) = &prompt.kept_intro {
        body = body.child(text(t, kept));
    }
    if !prompt.kept_groups.is_empty() {
        body = body.child(permissions(
            t,
            "ext-install-kept-permissions",
            &prompt.kept_groups,
        ));
    }
    let no = |s: &mut State, _: &mut Tx| {
        s.answer_extension_install(false);
    };
    let yes = |s: &mut State, _: &mut Tx| {
        s.answer_extension_install(true);
    };
    Some(ui::question(
        t,
        "ext-install",
        title,
        format!("Install extension: {title}"),
        body,
        [
            ui::button(t, "ext-install-cancel", "Cancel", Tone::Normal, no),
            ui::button(t, "ext-install-accept", "Add", Tone::Primary, yes),
        ],
        no,
    ))
}

fn permission(s: &State, t: &ThemeTokens) -> Option<El> {
    let prompt = s.extensions.permission_prompt.as_ref()?;
    let title = or(&prompt.title, "Extension permissions");
    let mut body = body(t, "ext-perm");
    if !prompt.intro.trim().is_empty() {
        body = body.child(text(t, &prompt.intro));
    }
    if !prompt.groups.is_empty() {
        body = body.child(permissions(t, "ext-perm-permissions", &prompt.groups));
    }
    let no = |s: &mut State, _: &mut Tx| {
        s.answer_extension_permission(false);
    };
    let yes = |s: &mut State, _: &mut Tx| {
        s.answer_extension_permission(true);
    };
    Some(ui::question(
        t,
        "ext-perm",
        title,
        title,
        body,
        [
            ui::button(t, "ext-perm-deny", "Deny", Tone::Normal, no),
            ui::button(t, "ext-perm-allow", "Allow", Tone::Primary, yes),
        ],
        no,
    ))
}
