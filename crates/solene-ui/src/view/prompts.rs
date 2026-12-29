//! Questions from the browser on behalf of a page: permissions, sign-in,
//! files. The safe answer has the focus, and a page can't draw over these.

use rune::{Color, Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, el, row};

use crate::icons;
use crate::shell::{Shell, on};
use crate::state::{FilePickerState, PromptField, PromptKind, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, MEDIUM, REGULAR, Tone, size, sp};

pub(crate) fn overlay(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    let prompt = s.current_prompt()?;
    let mut body = col()
        .w_full()
        .gap(sp(t, 12.0))
        .child(ui::dialog_text(t, prompt.message.clone()).key("prompt-message"));
    match &prompt.kind {
        PromptKind::Authentication { .. } => {
            if let Some(value) = s.current_auth_username() {
                let field = Field::new("prompt-username", "User name", value).hint("User name");
                body = body.child(input(t, field, PromptField::Username));
            }
            if let Some(value) = s.current_auth_password() {
                let field = Field::new("prompt-password", "Password", value)
                    .hint("Password")
                    .secret();
                body = body.child(input(t, field, PromptField::Password));
            }
        }
        PromptKind::DownloadPath { .. } => {
            if let Some(value) = s.current_download_path_input() {
                let field = Field::new("prompt-path-input", "Save as", value).hint("Save as");
                body = body.child(input(t, field, PromptField::Path));
            }
            if let Some(error) = s.current_download_path_error() {
                body = body.child(problem(t, "prompt-path-error", error));
            }
        }
        PromptKind::FilePicker {
            allow_multiple,
            accepted_types,
            ..
        } => {
            if let Some(picker) = s.current_file_picker() {
                body = body.child(files(t, picker, *allow_multiple, accepted_types.trim()));
            }
        }
        PromptKind::ClipboardRead { .. }
        | PromptKind::Permission { .. }
        | PromptKind::OpenDownload { .. } => {}
    }

    let allow_enabled = match &prompt.kind {
        PromptKind::FilePicker { .. } => s
            .current_file_picker()
            .is_some_and(|picker| !picker.selected.is_empty()),
        _ => true,
    };
    // Nothing about a permission is recommended; a form has a main action.
    let main = match &prompt.kind {
        PromptKind::Authentication { .. }
        | PromptKind::FilePicker { .. }
        | PromptKind::DownloadPath { .. } => Tone::Primary,
        _ => Tone::Normal,
    };
    let mut actions = vec![
        ui::button(
            t,
            "prompt-safe",
            prompt.safe_label.clone(),
            Tone::Normal,
            |s, tx| s.dismiss_current_prompt(tx),
        )
        .autofocus(),
    ];
    if !prompt.allow_label.is_empty() {
        actions.push(ui::button_if(
            t,
            "prompt-allow",
            prompt.allow_label.clone(),
            main,
            allow_enabled,
            |s, tx| s.allow_current_prompt(tx),
        ));
    }
    if let Some(extra) = &prompt.extra_label {
        actions.push(ui::button(
            t,
            "prompt-extra",
            extra.clone(),
            Tone::Normal,
            |s, tx| s.allow_always_current_prompt(tx),
        ));
    }
    Some(
        ui::question(
            t,
            "prompt-card",
            prompt.title.clone(),
            format!("{} for {}", prompt.title, prompt.site),
            body,
            actions,
            |s, tx| s.cancel_current_prompt(tx),
        )
        .hit(),
    )
}

fn input(t: &ThemeTokens, field: Field<'_>, which: PromptField) -> El {
    field.build(
        t,
        move |s| s.prompt_field(which),
        move |s, _| {
            if matches!(which, PromptField::Path) {
                s.clear_current_download_path_error();
            }
        },
        move |s, event: &KeyEvent, tx: &mut Tx| {
            if event.key == Key::Escape {
                s.cancel_current_prompt(tx);
            } else if !ui::is_enter(event) {
                return false;
            } else if matches!(which, PromptField::Path) {
                s.allow_current_prompt(tx);
            } else {
                s.submit_authentication_prompt(tx);
            }
            true
        },
    )
}

fn problem(t: &ThemeTokens, key: &str, error: &str) -> El {
    ui::words(t, error, size::SMALL, MEDIUM, t.danger)
        .key(key.to_string())
        .role("alert")
        .wrap()
}

/// Solene's own picker, for desktops without a file dialog.
fn files(t: &ThemeTokens, picker: &FilePickerState, multiple: bool, accepted: &str) -> El {
    let accepted = if accepted.is_empty() {
        "Any file".to_string()
    } else {
        format!("Accepts {accepted}")
    };
    let folder = picker.dir.display().to_string();
    let up = ui::button_if(
        t,
        "picker-up",
        "Up",
        Tone::Normal,
        picker.dir.parent().is_some(),
        |s, _| {
            s.file_picker_go_up();
        },
    );
    let place = row().w_full().gap(sp(t, 12.0)).center_y().child(up).child(
        ui::plain(t, folder.clone(), size::SMALL, MEDIUM, t.text_secondary)
            .key("picker-dir")
            .role("status")
            .label(format!("Current folder: {folder}"))
            .grow(1.0)
            .min_w(0.0)
            .truncate_head(),
    );
    let mut list = col()
        .key("picker-list")
        .role("listbox")
        .label("Files")
        .w_full()
        .max_h(240.0)
        .gap(2.0)
        .scroll(ScrollSpec::default());
    if picker.entries.is_empty() {
        list = list.child(
            ui::words(
                t,
                "This folder is empty",
                size::SMALL,
                REGULAR,
                t.text_muted,
            )
            .key("picker-empty")
            .padding(sp(t, 8.0)),
        );
    }
    for (index, entry) in picker.entries.iter().enumerate() {
        let path = entry.path.clone();
        let chosen = entry
            .path
            .to_str()
            .is_some_and(|path| picker.selected.iter().any(|known| known == path));
        let is_dir = entry.is_dir;
        let item = row()
            .key(format!("picker-entry-{index}"))
            .w_full()
            .h(sp(t, 32.0))
            .px(sp(t, 8.0))
            .gap(sp(t, 10.0))
            .center_y()
            .shrink_by(0.0)
            .on_press(on(move |s: &mut State, _: &mut Tx| {
                if is_dir {
                    s.file_picker_navigate_to(&path);
                } else {
                    s.file_picker_select(&path);
                }
            }));
        let item = if is_dir {
            item.role("button")
                .label(format!("Open folder {}", entry.name))
        } else {
            item.role(if multiple { "checkbox" } else { "option" })
                .label(entry.name.clone())
                .checked(chosen)
        };
        let fill = if chosen {
            t.accent_soft
        } else {
            Color::TRANSPARENT
        };
        let icon = match (is_dir, chosen) {
            (true, _) => &icons::FOLDER,
            (false, true) => &icons::CHECK,
            (false, false) => &icons::FILE,
        };
        list = list.child(
            ui::pressable(t, ui::rounded(t, item, t.radius_button), fill, true)
                .child(ui::glyph(icon, 14.0, t.text_secondary))
                .child(
                    ui::plain(t, entry.name.clone(), size::BODY, REGULAR, t.text)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate()
                        .a11y_hidden(),
                ),
        );
    }
    let error = picker.error.as_deref();
    col()
        .w_full()
        .gap(sp(t, 8.0))
        .child(place)
        .children(error.map(|error| problem(t, "picker-error", error)))
        .child(ui::group(t, [el().w_full().padding(6.0).child(list)]))
        .child(
            ui::plain(t, accepted.clone(), size::SMALL, REGULAR, t.text_muted)
                .key("picker-accepted")
                .role("status")
                .label(accepted)
                .truncate(),
        )
}
