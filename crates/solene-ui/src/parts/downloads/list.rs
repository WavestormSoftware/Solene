//! One download as a row, and the page with all of them.

use std::path::Path;

use rune::{Color, Cx, El, Icon, Key, ScrollSpec, Tx, col, row};
use solene_engine::{DownloadAction, DownloadEntry, DownloadStatus, EngineCommand};
use solene_services::filenames::{size_text, speed_text, time_left_text};
use solene_services::sun::{Zone, day_label};
use solene_store::DownloadState;

use crate::icons;
use crate::parts::tools::downloads_folder;
use crate::shell::{Shell, on};
use crate::state::{Notice, State, assess_download_open_risk, host_of_url};
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, IconButton, MEDIUM, REGULAR, STRONG, Tone, size, sp};

/// What the engine still knows, or what the store kept.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Id {
    Live(u64),
    Kept(i64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Running,
    Paused,
    Done,
    /// Done, and the file has been moved or deleted since.
    Gone,
    Failed,
    Stopped,
}

pub(super) struct Item {
    pub id: Id,
    pub stage: Stage,
    path: String,
    url: String,
    size: u64,
    total: Option<u64>,
    speed: u64,
    error: Option<String>,
    waiting: bool,
    can_retry: bool,
    /// The server can go on in the middle of the file.
    can_pause: bool,
    /// Unix seconds; `None` for one of this session.
    time: Option<i64>,
}

impl Item {
    fn live(s: &State, entry: &DownloadEntry) -> Self {
        let stage = match entry.status {
            DownloadStatus::InProgress => Stage::Running,
            DownloadStatus::Paused => Stage::Paused,
            DownloadStatus::Completed if is_gone(s, &entry.destination) => Stage::Gone,
            DownloadStatus::Completed => Stage::Done,
            DownloadStatus::Failed => Stage::Failed,
            DownloadStatus::Canceled => Stage::Stopped,
        };
        Self {
            id: Id::Live(entry.id),
            stage,
            path: entry.destination.clone(),
            url: entry.url.clone(),
            size: entry.downloaded_size,
            total: entry.total_size,
            speed: entry.bytes_per_second,
            error: entry.error.clone(),
            waiting: entry.waiting_to_retry,
            can_retry: entry.can_retry,
            can_pause: entry.can_resume,
            time: None,
        }
    }

    pub(super) fn done(&self) -> Option<f32> {
        let total = self.total.filter(|total| *total > 0)?;
        Some((self.size as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }

    fn status(&self) -> String {
        let of = match self.total {
            Some(total) => format!("{} of {}", size_text(self.size), size_text(total)),
            None => size_text(self.size),
        };
        let site = host_of_url(&self.url);
        let and = |first: String, rest: String| {
            if rest.is_empty() {
                first
            } else {
                format!("{first} · {rest}")
            }
        };
        match self.stage {
            Stage::Running if self.waiting => and("Waiting to try again".into(), of),
            Stage::Running => {
                let left = self
                    .total
                    .and_then(|total| time_left_text(total.saturating_sub(self.size), self.speed));
                let speed = (self.speed > 0).then(|| speed_text(self.speed));
                let rest: Vec<String> = speed.into_iter().chain(left).collect();
                and(of, rest.join(" · "))
            }
            Stage::Paused => and("Paused".into(), of),
            Stage::Done => and(size_text(self.size), site),
            Stage::Gone => "Moved or deleted".into(),
            Stage::Failed => match self.error.as_deref().filter(|error| !error.is_empty()) {
                Some(error) => and("Failed".into(), error.to_string()),
                None => and("Failed".into(), site),
            },
            Stage::Stopped => and("Canceled".into(), site),
        }
    }
}

fn is_gone(s: &State, path: &str) -> bool {
    s.parts.downloads.gone.iter().any(|gone| gone == path)
}

/// Newest first. A file is listed once, also when the store has it too.
pub(super) fn items(s: &State) -> Vec<Item> {
    let mut all: Vec<Item> = s
        .downloads
        .entries
        .values()
        .rev()
        .filter(|entry| entry.is_private == s.private_window)
        .map(|entry| Item::live(s, entry))
        .collect();
    if !s.private_window {
        for kept in s.store.downloads().list() {
            let path = kept.path.to_string_lossy().into_owned();
            if all.iter().any(|item| item.path == path) {
                continue;
            }
            all.push(Item {
                id: Id::Kept(kept.id),
                stage: match kept.state {
                    DownloadState::Finished if is_gone(s, &path) => Stage::Gone,
                    DownloadState::Finished => Stage::Done,
                    DownloadState::Interrupted => Stage::Failed,
                },
                path,
                url: kept.url,
                size: kept.size,
                total: None,
                speed: 0,
                error: None,
                waiting: false,
                can_pause: false,
                can_retry: true,
                time: Some(kept.time / 1000),
            });
        }
    }
    all
}

/// Look once when the list opens, not on every frame.
pub(super) fn look_for_files(s: &mut State) {
    s.parts.downloads.gone.clear();
    let gone = items(s)
        .into_iter()
        .filter(|item| item.stage == Stage::Done && !Path::new(&item.path).exists())
        .map(|item| item.path)
        .collect();
    s.parts.downloads.gone = gone;
}

pub(super) fn file_name(path: &str) -> String {
    let name = Path::new(path).file_name().unwrap_or_default();
    crate::state::sanitize_filename_for_display(&name.to_string_lossy())
}

/// A program asks first; everything else opens at once.
pub(super) fn open(s: &mut State, path: &str, tx: &mut Tx) {
    let file = Path::new(path);
    if !file.is_file() {
        s.parts.downloads.gone.push(path.to_string());
        s.notify(Notice::new("The file is no longer there").icon(&icons::CIRCLE_ALERT));
        return;
    }
    s.close_popover(tx);
    let risk = assess_download_open_risk(file);
    if risk.high_risk {
        s.show_open_download_prompt(path.to_string(), risk);
    } else if tx.open_path(file).is_err() {
        s.notify(Notice::new("The file didn't open").icon(&icons::CIRCLE_ALERT));
    }
}

fn reveal(s: &mut State, path: &str, tx: &mut Tx) {
    let file = Path::new(path);
    let shown = if file.exists() {
        tx.reveal_path(file)
    } else {
        tx.open_path(file.parent().unwrap_or(file))
    };
    if shown.is_err() {
        s.notify(Notice::new("The folder didn't open").icon(&icons::CIRCLE_ALERT));
    }
}

fn retry(s: &mut State, id: Id, url: &str) {
    match id {
        Id::Live(id) => s.download_action(id, DownloadAction::Retry),
        // The engine forgot this one, so it starts over.
        Id::Kept(_) => {
            let Some(view_id) = s.browser.tabs.iter().find_map(|tab| tab.view) else {
                s.notify(Notice::new("Open the site to download it again"));
                return;
            };
            let url = url.to_string();
            s.tell(|request_id| EngineCommand::DownloadUrl {
                request_id,
                view_id,
                url,
                prompt_for_path: false,
            });
        }
    }
}

/// Off the list; the file stays.
fn forget(s: &mut State, id: Id, path: &str) {
    if let Id::Live(id) = id {
        s.download_action(id, DownloadAction::Remove);
    }
    let kept = s.store.downloads().list();
    for old in kept {
        if old.path == Path::new(path) {
            s.store.downloads().remove(old.id);
        }
    }
}

fn picture(path: &str) -> &'static Icon {
    let ending = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ending.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" => &icons::IMAGE,
        "mp4" | "webm" | "mkv" | "mov" | "avi" => &icons::VIDEO,
        "mp3" | "ogg" | "opus" | "flac" | "wav" | "m4a" => &icons::MUSIC,
        "zip" | "gz" | "xz" | "bz2" | "zst" | "7z" | "rar" | "tar" => &icons::ARCHIVE,
        "deb" | "rpm" | "appimage" | "flatpakref" | "exe" | "msi" | "dmg" => &icons::PACKAGE,
        "pdf" | "txt" | "md" | "doc" | "docx" | "odt" | "csv" => &icons::FILE_TEXT,
        _ => &icons::FILE,
    }
}

/// `at` keeps the keys of the panel and the page apart.
pub(super) fn item_row(t: &ThemeTokens, at: &'static str, item: &Item) -> El {
    let tag = match item.id {
        Id::Live(id) => id.to_string(),
        Id::Kept(id) => format!("kept-{id}"),
    };
    let key = |part: &str| format!("{at}-{part}-{tag}");
    let name = file_name(&item.path);
    let status = item.status();
    let running = matches!(item.stage, Stage::Running | Stage::Paused);
    let ready = item.stage == Stage::Done;
    let mark = if running {
        // The mark is the way: a ring that fills.
        row()
            .size(sp(t, 32.0), sp(t, 32.0))
            .center()
            .child(ui::progress_ring(t, 22.0, item.done()))
    } else {
        let ink = if ready {
            t.text_secondary
        } else {
            t.text_muted
        };
        ui::rounded(
            t,
            row().size(sp(t, 32.0), sp(t, 32.0)).center(),
            t.radius_button,
        )
        .fill(t.address_bg)
        .child(ui::glyph(picture(&item.path), 16.0, ink))
    };
    let tone = if item.stage == Stage::Failed {
        t.danger
    } else {
        t.text_muted
    };
    let copy = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            ui::plain(
                t,
                name.clone(),
                size::BODY,
                MEDIUM,
                if item.stage == Stage::Gone {
                    t.text_muted
                } else {
                    t.text
                },
            )
            .truncate()
            .a11y_hidden(),
        )
        .child(
            ui::plain(t, status.clone(), size::SMALL, REGULAR, tone)
                .key(key("status"))
                .truncate()
                .a11y_hidden(),
        );
    let mut controls = row().gap(2.0).center_y();
    let small = |part: &str, title: &str, icon| {
        IconButton::new(key(part), format!("{title} {name}"), icon).small()
    };
    let act = |action: DownloadAction| {
        let id = item.id;
        move |s: &mut State, _: &mut Tx| {
            if let Id::Live(id) = id {
                s.download_action(id, action);
            }
        }
    };
    let (path, url, id) = (item.path.clone(), item.url.clone(), item.id);
    match item.stage {
        Stage::Running if !item.can_pause => {}
        Stage::Running => {
            controls = controls
                .child(small("pause", "Pause", &icons::PAUSE).build(t, act(DownloadAction::Pause)));
        }
        Stage::Paused => {
            controls = controls.child(
                small("resume", "Resume", &icons::PLAY).build(t, act(DownloadAction::Resume)),
            );
        }
        Stage::Done => {
            controls = controls.child(
                small("folder", "Show in folder", &icons::FOLDER_OPEN)
                    .build(t, move |s, tx| reveal(s, &path, tx)),
            );
        }
        Stage::Gone | Stage::Failed | Stage::Stopped => {
            if item.can_retry {
                controls = controls.child(
                    small("retry", "Download again", &icons::ROTATE_CW)
                        .build(t, move |s, _| retry(s, id, &url)),
                );
            }
        }
    }
    let path = item.path.clone();
    controls = controls.child(if running {
        small("cancel", "Cancel", &icons::X).build(t, act(DownloadAction::Cancel))
    } else {
        small("remove", "Remove from the list:", &icons::X).build(t, move |s, tx| {
            forget(s, id, &path);
            tx.motion(s.motion().standard());
        })
    });
    let base = row()
        .key(key("row"))
        .label(format!("{name}, {status}"))
        .w_full()
        .min_h(sp(t, 52.0))
        .px(sp(t, 10.0))
        .py(sp(t, 6.0))
        .gap(sp(t, 12.0))
        .center_y();
    let base = ui::rounded(t, base, ui::item_radius(t));
    let base = if ready {
        let path = item.path.clone();
        ui::pressable(t, base, Color::TRANSPARENT, true)
            .role("button")
            .on_press(on(move |s: &mut State, tx: &mut Tx| open(s, &path, tx)))
    } else {
        base.role("group")
    };
    base.child(mark).child(copy).child(controls)
}

pub(super) fn open_folder(s: &mut State, tx: &mut Tx) {
    let opened = downloads_folder(s).is_some_and(|folder| tx.open_path(folder).is_ok());
    if !opened {
        s.notify(Notice::new("The folder didn't open").icon(&icons::CIRCLE_ALERT));
    }
}

pub(super) fn page(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> El {
    let all = items(s);
    let some = !all.is_empty();
    let head = row()
        .w_full()
        .gap(sp(t, 8.0))
        .center_y()
        .child(
            ui::words(t, "Downloads", size::TITLE, STRONG, t.text)
                .role("heading")
                .grow(1.0),
        )
        .children(some.then(|| {
            ui::button(t, "downloads-clear", "Clear list", Tone::Quiet, |s, tx| {
                let idle = items(s)
                    .into_iter()
                    .filter(|item| !matches!(item.stage, Stage::Running | Stage::Paused));
                for item in idle.collect::<Vec<_>>() {
                    forget(s, item.id, &item.path);
                }
                tx.motion(s.motion().standard());
            })
        }))
        .child(ui::button(
            t,
            "downloads-folder",
            "Open folder",
            Tone::Normal,
            open_folder,
        ));
    let mut body = col()
        .w_full()
        .max_w(sp(t, 720.0))
        .px(sp(t, 24.0))
        .py(sp(t, 32.0))
        .gap(sp(t, 16.0))
        .child(head);
    if some {
        body = body.child(ui::search_field(
            t,
            Field::new(
                "downloads-find",
                "Search downloads",
                &s.parts.downloads.find,
            )
            .hint("Search downloads"),
            |s| &mut s.parts.downloads.find,
            |_, _| {},
            |s, event, _| {
                let clear = event.key == Key::Escape && !s.parts.downloads.find.text.is_empty();
                if clear {
                    s.parts.downloads.find.clear();
                }
                clear
            },
        ));
    }
    let wanted = s.parts.downloads.find.text.trim().to_lowercase();
    let zone = Zone::system();
    let now = solene_store::now() / 1000;
    let mut groups: Vec<(String, Vec<El>)> = Vec::new();
    for item in all {
        let found = wanted.is_empty()
            || file_name(&item.path).to_lowercase().contains(&wanted)
            || host_of_url(&item.url).to_lowercase().contains(&wanted);
        if !found {
            continue;
        }
        let day = day_label(item.time.unwrap_or(now), now, &zone);
        let row = item_row(t, "download", &item);
        match groups.last_mut().filter(|(last, _)| *last == day) {
            Some((_, rows)) => rows.push(row),
            None => groups.push((day, vec![row])),
        }
    }
    if groups.is_empty() {
        let (title, note) = if some {
            ("Nothing found", "Try a part of the file name or the site.")
        } else {
            ("No downloads yet", "Files you save show up here.")
        };
        body = body.child(ui::empty_state(t, &icons::DOWNLOAD, title, note, None));
    }
    for (day, rows) in groups {
        body = body.child(
            col()
                .w_full()
                .gap(sp(t, 8.0))
                .child(ui::section_title(t, day))
                .child(col().w_full().children(rows)),
        );
    }
    col()
        .key("downloads-page")
        .role("main")
        .label("Downloads")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}

// Snapshots

pub(super) fn samples(s: &mut State) {
    let entry = |id: u64, name: &str, status, size, total: u64, speed| DownloadEntry {
        id,
        url: format!("https://files.example/{name}"),
        destination: format!("/tmp/{name}"),
        status,
        is_private: false,
        downloaded_size: size,
        total_size: Some(total),
        can_resume: true,
        can_retry: true,
        waiting_to_retry: false,
        bytes_per_second: speed,
        error: (status == DownloadStatus::Failed).then(|| "The connection was lost".to_string()),
    };
    use DownloadStatus::{Completed, Failed, InProgress, Paused};
    for one in [
        entry(
            1,
            "Tide tables 2027.pdf",
            Completed,
            2_400_000,
            2_400_000,
            0,
        ),
        entry(2, "holiday-photos.zip", Failed, 31_000_000, 88_000_000, 0),
        entry(3, "field-recording.flac", Paused, 18_000_000, 64_000_000, 0),
        entry(
            4,
            "solene-0.2-x86_64-with-a-remarkably-long-name.AppImage",
            InProgress,
            92_000_000,
            148_000_000,
            6_400_000,
        ),
    ] {
        s.downloads.entries.insert(one.id, one);
    }
}

fn blank_page(s: &mut State) {
    crate::state::reset_browser(s);
    let tab = s.browser.new_tab("solene://downloads", "Downloads");
    s.browser.active_tab = Some(tab);
    s.browser.finish_load(tab, None, None);
    s.address_focused = false;
}

pub(super) fn scene(s: &mut State) {
    blank_page(s);
    samples(s);
    let store = s.store.downloads();
    for name in ["Almanac.epub", "ferry-ticket.pdf"] {
        let url = format!("https://post.example/{name}");
        store.add(
            Path::new(&format!("/tmp/{name}")),
            &url,
            840_000,
            DownloadState::Finished,
        );
    }
}

pub(super) fn scene_empty(s: &mut State) {
    blank_page(s);
}
