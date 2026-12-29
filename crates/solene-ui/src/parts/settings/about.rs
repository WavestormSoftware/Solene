//! What Solene is, where it keeps its files, and the default browser.

use std::time::Duration;

use rune::{El, Tx, col, row};
use solene_services::desktop;

use crate::state::{Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, REGULAR, STRONG, Tone, size, sp};

pub(super) fn ask_default(s: &mut State) {
    if cfg!(test) || s.private_window {
        return;
    }
    s.background(
        || {
            let reply = desktop::is_default_query().run().ok()?;
            Some(desktop::is_default_reply(&reply))
        },
        |s, answer| s.parts.settings.default_browser = answer,
    );
}

fn become_default(s: &mut State, _: &mut Tx) {
    s.background(
        || {
            let dir = desktop::applications_dir().ok_or("There is no home folder.")?;
            let exec = std::env::current_exe().map_err(|error| error.to_string())?;
            desktop::install_desktop_entry(&dir, &exec).map_err(|error| error.to_string())?;
            let ran = desktop::set_default()
                .iter()
                .map(|command| command.run().is_ok())
                .fold(false, |any, ok| any | ok);
            // Some desktops write the choice a moment later.
            std::thread::sleep(Duration::from_millis(300));
            let now = desktop::is_default_query()
                .run()
                .is_ok_and(|reply| desktop::is_default_reply(&reply));
            if ran && now {
                Ok(())
            } else {
                Err("Choose it in the settings of your desktop.".to_string())
            }
        },
        |s, result: Result<(), String>| {
            s.parts.settings.default_browser = Some(result.is_ok());
            s.notify(match result {
                Ok(()) => Notice::new("Solene opens your links now"),
                Err(why) => Notice::new(format!("Solene is not the default browser. {why}")),
            });
        },
    );
}

pub(super) fn default_browser(s: &State, t: &ThemeTokens) -> El {
    let is = s.parts.settings.default_browser == Some(true);
    let control = if is {
        ui::words(t, "Yes", size::BODY, REGULAR, t.text_secondary)
    } else {
        ui::button(
            t,
            "settings-default-browser",
            "Make default",
            Tone::Normal,
            become_default,
        )
    };
    let note = "Links in other apps open in Solene.";
    super::rows::titled(
        t,
        "This computer",
        vec![ui::setting_row(t, "Default browser", note, control)],
    )
}

fn fact(t: &ThemeTokens, name: &str, value: String) -> El {
    ui::setting_row(
        t,
        name,
        "",
        ui::plain(t, value, size::BODY, REGULAR, t.text_secondary)
            .selectable(true)
            .wrap()
            .max_w(380.0),
    )
}

pub(super) fn view(s: &State, t: &ThemeTokens) -> El {
    let head = row()
        .gap(sp(t, 16.0))
        .center_y()
        .child(rune::icon(&crate::icons::SOLENE_LOGO, 56.0))
        .child(
            col()
                .gap(4.0)
                .child(ui::words(t, "Solene", size::TITLE, STRONG, t.text))
                .child(ui::words(
                    t,
                    format!("Version {}", env!("CARGO_PKG_VERSION")),
                    size::BODY,
                    MEDIUM,
                    t.text_secondary,
                )),
        );
    let open = ui::button(t, "settings-open-file", "Open", Tone::Normal, |s, tx| {
        let path = s.config_store.path().to_path_buf();
        // It is only there once something was changed.
        let ready = path.exists() || s.commit_config(s.config.clone());
        if !ready || tx.open_path(&path).is_err() {
            s.notify(Notice::new("The file didn't open"));
        }
    });
    let path = s.config_store.path().display().to_string();
    let diagnostics = ui::button(t, "settings-diagnostics", "Show", Tone::Normal, |s, _| {
        s.navigate_active("solene://diagnostics")
    });
    col().w_full().gap(sp(t, 28.0)).child(head).child(ui::group(
        t,
        vec![
            fact(t, "Page engine", "Ladybird".to_string()),
            fact(t, "Interface", "Rune".to_string()),
            ui::setting_row(
                t,
                "Settings file",
                &format!("{path}. Changes in the file count at once."),
                open,
            ),
            ui::setting_row(
                t,
                "Diagnostics",
                "How pages reach the screen, for a bug report.",
                diagnostics,
            ),
        ],
    ))
}
