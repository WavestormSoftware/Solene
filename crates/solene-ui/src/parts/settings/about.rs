//! What Solene is, where it keeps its files, and the default browser.

use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

use rune::{Cx, El, Tx, col, row};
use solene_engine::build;
use solene_services::desktop;

use crate::shell::Shell;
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

static COMMIT: OnceLock<&'static str> = OnceLock::new();

pub(crate) fn set_commit(commit: Option<&'static str>) {
    if let Some(commit) = commit {
        let _ = COMMIT.set(commit);
    }
}

fn version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    match COMMIT.get() {
        Some(commit) => format!("{version} ({commit})"),
        None => version.to_string(),
    }
}

/// "Fedora Linux 43", from the file every distribution has for it.
fn system() -> &'static str {
    static NAME: LazyLock<String> = LazyLock::new(|| {
        let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        name_in(&text).unwrap_or_else(|| "Linux".into())
    });
    // A picture must look the same on every computer.
    if cfg!(test) { "Linux" } else { &NAME }
}

fn name_in(os_release: &str) -> Option<String> {
    let mut lines = os_release.lines();
    let name = lines.find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
    let name = name.trim().trim_matches(['"', '\'']);
    (!name.is_empty()).then(|| name.to_string())
}

struct Fact {
    name: &'static str,
    note: String,
    value: String,
}

fn fact(name: &'static str, note: &str, value: impl Into<String>) -> Fact {
    Fact {
        name,
        note: note.to_string(),
        value: value.into(),
    }
}

/// The graphics chip that draws the window, and by which way.
fn graphics(cx: &Cx<Shell>) -> (String, String) {
    let Some(info) = cx.gpu_adapter_info() else {
        return ("The processor".into(), "without a graphics chip".into());
    };
    let way = match format!("{:?}", info.backend).as_str() {
        "Gl" => "with OpenGL".to_string(),
        name => format!("with {name}"),
    };
    (info.name.clone(), way)
}

fn engine_facts() -> Vec<Fact> {
    let mut all = vec![
        fact(
            "Name and version",
            "An independent engine, not based on that of Chrome, Firefox or Safari.",
            format!("{} {}", build::NAME, build::VERSION),
        ),
        fact(
            "Source",
            "The exact state of the engine's code.",
            build::COMMIT.get(..12).unwrap_or(build::COMMIT),
        ),
        fact(
            "Changed by Solene",
            "Printing, proxies, ad blocking, sessions, extensions of both stores, and repairs.",
            format!("{} changes", build::patches().count()),
        ),
        fact(
            "JavaScript and WebAssembly",
            "The engine's own, not V8 or SpiderMonkey.",
            "LibJS, LibWasm",
        ),
        fact(
            "Builds on",
            "Drawing, text, network, encryption, and video and sound.",
            "Skia, HarfBuzz, curl, OpenSSL, FFmpeg",
        ),
        fact(
            "Extensions",
            "WebExtensions, Manifest V2 and V3.",
            "addons.mozilla.org, Chrome Web Store",
        ),
    ];
    if !build::IS_REAL {
        let note = "This build has no engine. It shows pictures of pages.";
        all.insert(0, fact("Test build", note, "No engine"));
    }
    all
}

fn facts(s: &State, cx: &Cx<Shell>) -> Vec<(&'static str, Vec<Fact>)> {
    let (chip, way) = graphics(cx);
    let direct = s.gpu.enabled && s.gpu.fallback_views.is_empty();
    let window = if crate::state::is_x11() {
        "X11"
    } else {
        "Wayland"
    };
    let machine = vec![
        fact("System", "", format!("{}, {window}", system())),
        fact("Processor type", "", std::env::consts::ARCH),
        fact("Graphics", &format!("Draws the window, {way}."), chip),
        fact(
            "Pages reach the screen",
            if direct {
                "The fast way, without copies."
            } else {
                "Slower, but works with every graphics driver."
            },
            if direct {
                "On the graphics chip"
            } else {
                "Through memory"
            },
        ),
    ];
    let browser = vec![
        fact("Version", "", version()),
        fact("Interface", "Written in Rust.", "Rune"),
    ];
    vec![
        ("Solene", browser),
        ("Page engine", engine_facts()),
        ("This computer", machine),
    ]
}

fn as_text(facts: &[(&'static str, Vec<Fact>)]) -> String {
    let mut text = String::new();
    for (group, facts) in facts {
        text.push_str(&format!("{group}\n"));
        for fact in facts {
            text.push_str(&format!("  {}: {}\n", fact.name, fact.value));
        }
    }
    text
}

fn shown(t: &ThemeTokens, fact: Fact) -> El {
    ui::setting_row(
        t,
        fact.name,
        &fact.note,
        ui::plain(t, fact.value, size::BODY, REGULAR, t.text_secondary)
            .selectable(true)
            .wrap()
            .max_w(300.0),
    )
}

pub(super) fn view(s: &State, t: &ThemeTokens, cx: &Cx<Shell>) -> El {
    let facts = facts(s, cx);
    let text = as_text(&facts);
    let copy = ui::button(
        t,
        "settings-copy-facts",
        "Copy details",
        Tone::Normal,
        move |s, tx| {
            tx.copy(text.clone());
            s.notify(Notice::new("Details copied").icon(&crate::icons::COPY));
        },
    );
    let head = row()
        .w_full()
        .gap(sp(t, 16.0))
        .center_y()
        .child(rune::icon(&crate::icons::SOLENE_LOGO, 56.0))
        .child(
            col()
                .gap(4.0)
                .child(ui::words(t, "Solene", size::TITLE, STRONG, t.text))
                .child(ui::words(
                    t,
                    "A web browser for Linux.",
                    size::BODY,
                    MEDIUM,
                    t.text_secondary,
                )),
        )
        .child(ui::grow())
        .child(copy);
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
    let groups = facts.into_iter().map(|(title, facts)| {
        let rows = facts.into_iter().map(|fact| shown(t, fact)).collect();
        super::rows::titled(t, title, rows)
    });
    let files = vec![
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
    ];
    col()
        .w_full()
        .gap(sp(t, 28.0))
        .child(head)
        .children(groups)
        .child(super::rows::titled(t, "Files and help", files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_details_name_the_engine_and_what_solene_changed() {
        let text = as_text(&[("Page engine", engine_facts())]);
        assert!(text.contains(build::VERSION), "{text}");
        assert_eq!(build::COMMIT.len(), 40);
        let patches: Vec<String> = build::patches().collect();
        assert!(patches.contains(&"print to pdf".to_string()), "{patches:?}");
    }

    #[test]
    fn the_system_has_the_name_it_gives_itself() {
        let text = "ID=x\nPRETTY_NAME=\"Fedora Linux 43\"\n";
        assert_eq!(name_in(text).as_deref(), Some("Fedora Linux 43"));
        assert_eq!(name_in("PRETTY_NAME=\n"), None);
    }
}
