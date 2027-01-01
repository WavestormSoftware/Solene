//! Save a page, picture in picture, darken a site, developer tools.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rune::{El, FileDialogOptions, Tx, col, row};
use solene_core::ViewId;
use solene_engine::{EngineCommand, EngineEvent};
use solene_store::sites::DARK_MODE;

use super::{files, jobs, problem, shown_view};
use crate::icons;
use crate::state::{Notice, State, is_http_or_https};
use crate::theme::ThemeTokens;
use crate::ui::{self, Tone, sp};

/// Run a script on a page and read its answer as text.
fn script(
    s: &mut State,
    view_id: ViewId,
    source: &str,
    then: impl FnOnce(&mut State, Option<String>) + 'static,
) {
    s.query(
        |request_id| EngineCommand::RunScript {
            request_id,
            view_id,
            source: source.into(),
        },
        move |s, event| {
            let answer = match event {
                EngineEvent::ScriptResult {
                    json: Some(json), ..
                } => serde_json::from_str::<String>(&json).ok(),
                _ => None,
            };
            then(s, answer);
        },
    );
}

// Saving

const TEXT_SCRIPT: &str = r#"String((document.body || document.documentElement).innerText || "")"#;

pub(super) fn save(s: &mut State, tx: &mut Tx) {
    let (Some(view), Some(tab)) = (shown_view(s), s.browser.active_tab()) else {
        return problem(s, "There is no page to save");
    };
    let name = files::name_of(&tab.title, "html");
    let mut options = FileDialogOptions::new()
        .filter("Web page, HTML only", &["html", "htm"])
        .filter("Text", &["txt"]);
    options.title = "Save page".into();
    options.directory = files::downloads(s).filter(|folder| folder.is_dir());
    options.file_name = Some(name);
    let answered = crate::shell::on1(
        move |s: &mut State, answer: rune::FileDialogResult, _: &mut Tx| match answer {
            Ok(Some(path)) => fetch(s, view, path),
            Ok(None) => {}
            Err(error) => problem(s, format!("The file dialog didn't open: {error}")),
        },
    );
    tx.save_file(options, answered);
}

fn fetch(s: &mut State, view_id: ViewId, path: PathBuf) {
    let text = path
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("txt"));
    if text {
        script(s, view_id, TEXT_SCRIPT, |s, text| match text {
            Some(text) => write(s, path, text),
            None => problem(s, "The page didn't give its text"),
        });
        return;
    }
    s.query(
        |request_id| EngineCommand::GetPageSource {
            request_id,
            view_id,
        },
        |s, event| match event {
            EngineEvent::PageSource { source, .. } => write(s, path, source),
            _ => problem(s, "The page didn't give its source"),
        },
    );
}

fn write(s: &mut State, path: PathBuf, text: String) {
    let work = move || {
        let written = replace(&path, text.as_bytes());
        (path, written)
    };
    jobs::run(s, work, |s, (path, written), _| match written {
        Ok(()) => files::saved(s, path),
        Err(error) => problem(s, format!("The page wasn't saved: {error}")),
    });
}

/// The file dialog asked about replacing. A write that fails halfway must not
/// cost the old file.
fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (mut file, part) =
        solene_services::filenames::create_unique(folder, &format!("{name}.part"))?;
    let done = std::io::Write::write_all(&mut file, bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| std::fs::rename(&part, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

// Picture in picture

const PIP_SCRIPT: &str = r#"(() => {
  if (document.pictureInPictureElement) {
    document.exitPictureInPicture();
    return "left";
  }
  const size = v => { const r = v.getBoundingClientRect(); return r.width * r.height; };
  const videos = [...document.querySelectorAll("video")].filter(v => size(v) > 0);
  const video = videos.sort((a, b) => (b.paused ? 0 : 1) - (a.paused ? 0 : 1) || size(b) - size(a))[0];
  if (!video) return "none";
  if (!video.requestPictureInPicture) return "never";
  Promise.resolve(video.requestPictureInPicture()).catch(() => {});
  return "asked";
})()"#;
const PIP_CHECK: &str = r#"document.pictureInPictureElement ? "yes" : "no""#;

pub(super) fn picture_in_picture(s: &mut State) {
    let Some(view) = shown_view(s) else {
        return problem(s, "There is no page with a video here");
    };
    script(s, view, PIP_SCRIPT, move |s, answer| {
        match answer.as_deref() {
            Some("left") => {}
            Some("none") => problem(s, "There is no video on this page"),
            Some("asked") => {
                // The page may refuse, which only shows a moment later.
                let wait = || std::thread::sleep(Duration::from_millis(500));
                jobs::run(s, wait, move |s, (), _| {
                    script(s, view, PIP_CHECK, |s, answer| {
                        if answer.as_deref() != Some("yes") {
                            problem(s, "The video stayed. Try it from its right-click menu");
                        }
                    });
                });
            }
            _ => problem(s, "This page can't show a video on its own"),
        }
    });
}

// Dark pages

/// Turns light into dark and keeps pictures as they are. Pages that are dark
/// already stay so. The rules hang on an attribute, so they can be taken back.
const DARKEN: &str = r#"(() => {
  const root = document.documentElement;
  if (!root) return "none";
  if (root.dataset.soleneDark === "on") return "done";
  const seen = element => {
    if (!element) return null;
    const parts = (getComputedStyle(element).backgroundColor.match(/[\d.]+/g) || []).map(Number);
    if (parts.length < 3 || parts[3] === 0) return null;
    return (0.299 * parts[0] + 0.587 * parts[1] + 0.114 * parts[2]) / 255;
  };
  const light = seen(document.body) ?? seen(root) ?? 1;
  if (light < 0.4) return "dark";
  if (!("soleneDark" in root.dataset)) {
    const rules = `
      html[data-solene-dark=on] { filter: invert(.92) hue-rotate(180deg); background: #fff; }
      html[data-solene-dark=on] :is(img, video, canvas, iframe, embed, object, picture > *, [style*="background-image"]) { filter: invert(1) hue-rotate(180deg); }
      html[data-solene-dark=on] picture > img { filter: invert(1) hue-rotate(180deg); }`;
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(rules);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    } catch {
      const style = document.createElement("style");
      style.textContent = rules;
      (document.head || root).append(style);
    }
  }
  root.dataset.soleneDark = "on";
  return "done";
})()"#;
const LIGHTEN: &str = r#"(() => {
  const data = document.documentElement?.dataset;
  if (data?.soleneDark) data.soleneDark = "off";
  return "done";
})()"#;

fn page_url(s: &State, view: ViewId) -> Option<String> {
    let tab = s.browser.tab(s.tab_for_view(view)?)?;
    is_http_or_https(&tab.url).then(|| tab.url.clone())
}

/// What a page gets when it loads: its own choice, else the setting.
pub(crate) fn darkens(s: &State, url: &str) -> bool {
    let own = s.store.sites().get(url, &DARK_MODE);
    own.unwrap_or_else(|| s.parts.tools.dark.get() && s.config.on("pages.force_dark"))
}

pub(crate) fn darken(s: &mut State) {
    let Some((view, url)) = shown_view(s).and_then(|view| Some((view, page_url(s, view)?))) else {
        return problem(s, "Only web pages can be darkened");
    };
    let on = !darkens(s, &url);
    s.parts.page.touched(view);
    script(
        s,
        view,
        if on { DARKEN } else { LIGHTEN },
        move |s, answer| match answer.as_deref() {
            Some("dark") => problem(s, "This page is already dark"),
            Some("done") => {
                // The usual answer needs no note of its own.
                s.store.sites().set(&url, &DARK_MODE, None);
                if darkens(s, &url) != on {
                    s.store.sites().set(&url, &DARK_MODE, Some(on));
                }
                let text = if on {
                    "This site is dark from now on"
                } else {
                    "This site has its own colors again"
                };
                s.notify(
                    Notice::new(text)
                        .icon(&icons::CONTRAST)
                        .action("Undo", |s, _| darken(s)),
                );
            }
            _ => problem(s, "The page didn't change its colors"),
        },
    );
}

pub(super) fn event(s: &mut State, event: &EngineEvent) {
    if let EngineEvent::LoadFinished { view_id, .. } = event
        && page_url(s, *view_id).is_some_and(|url| darkens(s, &url))
    {
        script(s, *view_id, DARKEN, |_, _| {});
    }
}

// Developer tools

#[derive(Default)]
pub(super) struct DevTools {
    open: bool,
    port: Option<u32>,
}

pub(super) fn devtools_open(s: &State) -> bool {
    s.parts.tools.devtools.open
}

pub(super) fn open_devtools(s: &mut State, tx: &mut Tx) {
    s.parts.tools.devtools.open = true;
    tx.focus_when_shown("devtools-switch", false);
    tx.motion(s.motion().standard());
}

pub(super) fn close_devtools(s: &mut State, tx: &mut Tx) {
    s.parts.tools.devtools.open = false;
    tx.focus("page-surface", false);
    tx.motion(s.motion().quick());
}

fn set_devtools(s: &mut State, on: bool) {
    s.query(
        |request_id| EngineCommand::SetDevTools {
            request_id,
            enabled: on,
        },
        move |s, event| match event {
            EngineEvent::DevTools { enabled, port, .. } => {
                s.parts.tools.devtools.port = enabled.then_some(port);
                if on && !enabled {
                    problem(s, "The developer tools didn't start");
                }
            }
            _ => problem(s, "The developer tools didn't answer"),
        },
    );
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    let tools = &s.parts.tools.devtools;
    if !tools.open {
        return None;
    }
    let switch = ui::switch(
        t,
        "devtools-switch",
        "Allow a connection",
        tools.port.is_some(),
        |s, on, _| set_devtools(s, on),
    );
    let mut body = col()
        .w_full()
        .gap(sp(t, 14.0))
        .child(ui::dialog_text(
            t,
            "Solene has no inspector of its own. You can look into its pages from Firefox instead.",
        ))
        .child(ui::group(
            t,
            [ui::setting_row(
                t,
                "Allow a connection",
                "Programs on this computer can then read and change your pages. \
                 Turn it off when you are done.",
                switch,
            )],
        ));
    if let Some(port) = tools.port {
        let address = format!("localhost:{port}");
        let step = |n: &str, text: &str, value: &str, key: &str| {
            let copied = value.to_string();
            row()
                .w_full()
                .min_h(36.0)
                .gap(sp(t, 10.0))
                .center_y()
                .child(ui::number(t, n, ui::size::BODY, ui::MEDIUM, t.text_muted))
                .child(ui::words(
                    t,
                    text,
                    ui::size::BODY,
                    ui::REGULAR,
                    t.text_secondary,
                ))
                .child(ui::plain(t, value, ui::size::BODY, ui::MEDIUM, t.text).selectable(true))
                .child(ui::grow())
                .child(
                    ui::IconButton::new(key, "Copy", &icons::COPY)
                        .small()
                        .build(t, move |_, tx| tx.copy(copied.clone())),
                )
        };
        body = body.child(
            col()
                .w_full()
                .child(step(
                    "1",
                    "In Firefox, open",
                    "about:debugging",
                    "devtools-copy-page",
                ))
                .child(step(
                    "2",
                    "Add the network location",
                    &address,
                    "devtools-copy-address",
                )),
        );
    }
    let done = ui::button(t, "devtools-done", "Done", Tone::Primary, close_devtools);
    Some(ui::dialog(
        t,
        "devtools-dialog",
        "Developer tools",
        460.0,
        body,
        [done],
        close_devtools,
    ))
}

pub(super) fn scene(s: &mut State, on: bool) {
    super::scene_page(s, 11);
    s.parts.tools.devtools = DevTools {
        open: true,
        port: on.then_some(6000),
    };
}

#[cfg(test)]
mod tests;
