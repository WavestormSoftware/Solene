//! A setting or theme that can't be read. The last good one stays in use, so
//! this informs and doesn't alarm.

use rune::{El, Tx, row};

use crate::icons;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Tone, sp};

pub(crate) const HEIGHT: f32 = 44.0;

pub(super) fn banners(s: &State, t: &ThemeTokens, width: f32) -> Vec<El> {
    let mut all = Vec::new();
    if let Some(error) = &s.config_error {
        let path = s.config_store.path().to_path_buf();
        all.push(banner(
            t,
            "config-banner",
            "Your settings file has a mistake. Solene keeps the last good settings.",
            &error.to_string(),
            path,
            width,
        ));
    }
    if let Some(error) = &s.theme_error {
        let name = format!("{}.toml", s.config.appearance.theme);
        let theme = s.config_store.themes_dir().join(name);
        // A missing file can't be opened, the line that names it can.
        let path = if theme.is_file() {
            theme
        } else {
            s.config_store.path().to_path_buf()
        };
        all.push(banner(
            t,
            "theme-banner",
            "This theme can't be read. Solene keeps the last good one.",
            error,
            path,
            width,
        ));
    }
    all
}

fn banner(
    t: &ThemeTokens,
    key: &'static str,
    text: &str,
    detail: &str,
    path: std::path::PathBuf,
    width: f32,
) -> El {
    // What happened comes first; the detail is for who has room to read it.
    let roomy = width >= 820.0;
    let mut message = ui::words(t, text, ui::size::BODY, ui::MEDIUM, t.text)
        .truncate()
        .a11y_hidden();
    if roomy {
        message = message.shrink_by(0.0);
    }
    let detail_line = roomy.then(|| {
        ui::plain(t, detail, ui::size::SMALL, ui::REGULAR, t.text_muted)
            .truncate()
            .shrink()
            .min_w(0.0)
            .a11y_hidden()
    });
    let card = row()
        .key(key)
        .role("alert")
        .label(format!("{text} {detail}"))
        .w_full()
        .h(HEIGHT - 6.0)
        .pl(sp(t, 12.0))
        .pr(3.0)
        .gap(sp(t, 10.0))
        .center_y()
        .fill(t.address_bg)
        .child(ui::glyph(&icons::TRIANGLE_ALERT, ui::ICON, t.danger))
        .child(message)
        .children(detail_line)
        .child(ui::grow())
        .child(
            ui::button(
                t,
                format!("{key}-open"),
                "Open file",
                Tone::Quiet,
                move |s: &mut State, _: &mut Tx| open_file(s, &path),
            )
            .h(ui::CONTROL),
        );
    row()
        .w_full()
        .px(sp(t, 6.0))
        .pb(6.0)
        .child(ui::rounded(t, card, t.radius_button + 3.0))
}

fn open_file(s: &mut State, path: &std::path::Path) {
    let opened = std::process::Command::new("xdg-open").arg(path).spawn();
    match opened {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(_) => s.notify(
            crate::state::Notice::new(format!("Couldn't open {}", path.display()))
                .icon(&icons::TRIANGLE_ALERT),
        ),
    }
}
