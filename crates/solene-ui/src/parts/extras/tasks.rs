//! `solene://tasks`: what runs, what it takes, and a way to end it.

use std::time::Duration;

use rune::{El, ScrollSpec, Tx, col, row};
use solene_engine::{EngineCommand, ProcessInfo};

use crate::icons;
use crate::state::{Notice, State};
use crate::theme::ThemeTokens;
use crate::ui::{self, IconButton, MEDIUM, Mark, REGULAR, STRONG, size, sp};

/// Seconds between two looks, only while the page is in front.
const EVERY: f64 = 2.0;

#[derive(Default)]
pub(super) struct Ui {
    processes: Option<Vec<ProcessInfo>>,
    next: f64,
    open: bool,
}

pub(super) fn poll(s: &mut State, now: f64, tx: &mut Tx) {
    let open = s.is_window_visible()
        && s.browser
            .active_tab()
            .is_some_and(|tab| tab.url.starts_with("solene://tasks"));
    let tasks = &mut s.parts.extras.tasks;
    if !open {
        if tasks.open {
            *tasks = Ui::default();
        }
        return;
    }
    if !tasks.open {
        tasks.open = true;
        tasks.next = 0.0;
    }
    if now >= tasks.next {
        tasks.next = now + EVERY;
        s.tell(|request_id| EngineCommand::GetProcesses { request_id });
    }
    let left = s.parts.extras.tasks.next - now;
    tx.wake_after(Duration::from_secs_f64(left.max(0.05)));
}

pub(super) fn arrived(s: &mut State, processes: &[ProcessInfo]) -> bool {
    if !s.parts.extras.tasks.open {
        return false;
    }
    let mut processes = processes.to_vec();
    processes.sort_by_key(|one| (std::cmp::Reverse(one.memory_bytes), one.pid));
    s.parts.extras.tasks.processes = Some(processes);
    true
}

/// What a process does, in words for people.
fn job(kind: &str) -> &str {
    match kind {
        "Browser" => "Solene",
        "WebContent" => "Page",
        "RequestServer" => "Network",
        "ImageDecoder" => "Images",
        "Compositor" => "Drawing",
        "MediaServer" => "Sound and video",
        "AudioServer" => "Sound",
        "CameraServer" => "Camera",
        "ScreenCaptureServer" => "Screen sharing",
        "VideoDecoderServer" => "Video",
        "WebRTCClient" => "Calls",
        _ => "Helper",
    }
}

fn memory(bytes: u64) -> String {
    let megabytes = bytes as f64 / (1024.0 * 1024.0);
    if megabytes < 1000.0 {
        format!("{megabytes:.0} MB")
    } else {
        format!("{:.1} GB", megabytes / 1024.0)
    }
}

fn end(s: &mut State, pid: u32) {
    s.request(
        |request_id| EngineCommand::EndProcess { request_id, pid },
        |s, result| {
            s.parts.extras.tasks.next = 0.0;
            if result.is_err() {
                s.notify(Notice::new("This could not be ended").icon(&icons::CIRCLE_ALERT));
            }
        },
    );
}

fn cells(t: &ThemeTokens, cpu: El, memory: El, last: El) -> El {
    row()
        .gap(sp(t, 12.0))
        .center_y()
        .child(row().w(64.0).child(ui::grow()).child(cpu))
        .child(row().w(72.0).child(ui::grow()).child(memory))
        .child(row().w(28.0).child(last))
}

fn line(s: &State, t: &ThemeTokens, one: &ProcessInfo) -> El {
    let tabs: Vec<_> = one
        .views
        .iter()
        .filter_map(|view| {
            s.browser
                .tab(s.tab_for_view(solene_core::ViewId::new(*view))?)
        })
        .collect();
    let job = job(&one.kind);
    let title = match tabs.first() {
        Some(tab) if tabs.len() > 1 => format!("{} and {} more", tab.title, tabs.len() - 1),
        Some(tab) => tab.title.clone(),
        None if one.title.is_empty() || one.kind == "Browser" => job.to_string(),
        None => one.title.clone(),
    };
    let picture = match tabs.first() {
        Some(tab) => {
            let host = crate::state::host_of_url(&tab.url);
            let icon = s.tab_icon(tab);
            let mark = match &icon {
                Some(icon) => Mark::Picture(icon),
                None => Mark::Letter {
                    title: &title,
                    host: &host,
                },
            };
            ui::favicon(t, mark, 16.0)
        }
        None => ui::glyph(&icons::ACTIVITY, ui::ICON, t.text_muted),
    };
    let ink = t.text_secondary;
    let cpu = format!("{:.0}%", one.cpu_percent.max(0.0));
    let pid = one.pid;
    let label = format!("{title}, {job}, {cpu}, {}", memory(one.memory_bytes));
    let last = if one.kind == "Browser" {
        row()
    } else {
        IconButton::new(format!("task-{pid}-end"), format!("End {title}"), &icons::X)
            .small()
            .color(ink)
            .build(t, move |s, _| end(s, pid))
    };
    let mut names = row().grow(1.0).min_w(0.0).gap(sp(t, 8.0)).center_y().child(
        ui::plain(t, title.clone(), size::BODY, MEDIUM, t.text)
            .truncate()
            .shrink()
            .a11y_hidden(),
    );
    if title != job {
        names = names.child(
            ui::words(t, job, size::SMALL, REGULAR, t.text_muted)
                .truncate()
                .a11y_hidden(),
        );
    }
    ui::list_row(t, format!("task-{pid}"), sp(t, 44.0))
        .role("group")
        .label(label)
        .child(picture)
        .child(names)
        .child(cells(
            t,
            ui::number(t, cpu, size::BODY, REGULAR, ink).a11y_hidden(),
            ui::number(t, memory(one.memory_bytes), size::BODY, REGULAR, ink).a11y_hidden(),
            last,
        ))
}

pub(super) fn page(s: &State, t: &ThemeTokens) -> El {
    let processes = s
        .parts
        .extras
        .tasks
        .processes
        .as_deref()
        .unwrap_or_default();
    let total: u64 = processes.iter().map(|one| one.memory_bytes).sum();
    let mut head = row().w_full().gap(sp(t, 8.0)).center_y().child(
        ui::words(t, "Task manager", size::TITLE, STRONG, t.text)
            .role("heading")
            .grow(1.0),
    );
    if total > 0 {
        head = head.child(ui::number(
            t,
            format!("{} in use", memory(total)),
            size::BODY,
            REGULAR,
            t.text_muted,
        ));
    }
    let name = |text| ui::words(t, text, size::SMALL, MEDIUM, t.text_muted);
    let names = row()
        .w_full()
        .h(sp(t, 28.0))
        .px(sp(t, 10.0))
        .center_y()
        .child(name("Task").grow(1.0))
        .child(cells(t, name("CPU"), name("Memory"), row()));
    let rows = processes.iter().map(|one| line(s, t, one));
    let body = col()
        .w_full()
        .max_w(sp(t, 760.0))
        .px(sp(t, 24.0))
        .py(sp(t, 32.0))
        .gap(sp(t, 16.0))
        .child(head)
        .child(col().w_full().child(names).children(rows));
    col()
        .key("tasks-page")
        .role("main")
        .label("Task manager")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}

pub(super) fn scene(s: &mut State) {
    crate::state::reset_browser(s);
    let wiki = s.browser.new_tab(
        "https://en.wikipedia.org/wiki/Web_browser",
        "Web browser — Wikipedia",
    );
    let view = solene_core::ViewId::new(77);
    s.browser.set_view(wiki, Some(view));
    let tab = s.browser.new_tab("solene://tasks", "Task manager");
    s.browser.active_tab = Some(tab);
    s.browser.finish_load(tab, None, None);
    s.address_focused = false;
    s.parts.extras.tasks.open = true;
    s.parts.extras.tasks.next = 1e6;
    let one = |pid, kind: &str, title: &str, megabytes: u64, cpu_percent, views| ProcessInfo {
        pid,
        kind: kind.into(),
        title: title.into(),
        memory_bytes: megabytes << 20,
        cpu_percent,
        views,
    };
    s.parts.extras.tasks.processes = Some(vec![
        one(11, "WebContent", "", 312, 4.2, vec![view.get()]),
        one(10, "Browser", "", 184, 1.0, vec![]),
        one(12, "RequestServer", "", 41, 0.3, vec![]),
        one(13, "ImageDecoder", "", 22, 0.0, vec![]),
    ]);
}
