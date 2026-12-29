//! Downloads page. Owned by the downloads/prompts builder.

use std::path::Path;

use rune::{El, ScrollSpec, Tx, col, el, row};
use solene_core::TabState;
use solene_engine::{DownloadAction, DownloadEntry, DownloadStatus};

use crate::state::{State, host_of_url};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, radius_for, ui_text};

fn download_button(
    key: String,
    label: &'static str,
    primary: bool,
    focused: bool,
    t: &ThemeTokens,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let fill = if primary { t.accent } else { t.control_hover };
    let hover = if primary {
        t.accent.alpha(0.9)
    } else {
        t.control_pressed
    };
    let press = if primary {
        t.accent.alpha(0.8)
    } else {
        t.divider
    };
    let text_color = if primary { t.accent_text } else { t.text };
    let button = row()
        .key(key)
        .role("button")
        .label(label.to_string())
        .h(30.0)
        .px(12.0)
        .center_y()
        .radius(t.radius_button)
        .fill(fill)
        .hover(hover)
        .press(press)
        .focusable(true)
        .press_on_return()
        .on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            on_press(s, tx)
        }))
        .child(ui_text(label, t, 12.0, 600.0, text_color).a11y_hidden());
    focus_border(button, t, focused, None)
}

fn filename_for(destination: &str) -> String {
    Path::new(destination)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if destination.trim().is_empty() {
                "Download".to_string()
            } else {
                destination.to_string()
            }
        })
}

fn download_host(url: &str) -> String {
    let host = host_of_url(url);
    if host.is_empty() {
        url.trim().to_string()
    } else {
        host
    }
}

fn status_text(download: &DownloadEntry) -> &'static str {
    if download.waiting_to_retry
        && matches!(
            download.status,
            DownloadStatus::InProgress | DownloadStatus::Paused
        )
    {
        return "Waiting to retry";
    }
    match download.status {
        DownloadStatus::InProgress => "In progress",
        DownloadStatus::Paused => "Paused",
        DownloadStatus::Completed => "Completed",
        DownloadStatus::Canceled => "Canceled",
        DownloadStatus::Failed => "Failed",
    }
}

fn progress_fraction(download: &DownloadEntry) -> f32 {
    if download.status == DownloadStatus::Completed {
        return 1.0;
    }
    download
        .total_size
        .filter(|total| *total > 0)
        .map(|total| (download.downloaded_size as f64 / total as f64).clamp(0.0, 1.0) as f32)
        .unwrap_or(0.0)
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if value < MB {
        format!("{:.1} KB", value / KB)
    } else if value < GB {
        format!("{:.1} MB", value / MB)
    } else {
        format!("{:.1} GB", value / GB)
    }
}

fn bytes_text(download: &DownloadEntry) -> String {
    let downloaded = format_bytes(download.downloaded_size);
    match download.total_size {
        Some(total) if total > 0 => format!("{downloaded} of {}", format_bytes(total)),
        _ => format!("{downloaded} downloaded"),
    }
}

fn download_row(s: &State, t: &ThemeTokens, download: &DownloadEntry) -> El {
    let id = download.id;
    let filename = filename_for(&download.destination);
    let host = download_host(&download.url);
    let status = status_text(download);
    let failed = download.status == DownloadStatus::Failed;
    let fraction = progress_fraction(download);
    let percent = (fraction * 100.0).round().clamp(0.0, 100.0) as u32;

    let mut card = col()
        .key(format!("download-{id}"))
        .role("listitem")
        .label(format!("{filename}, {status}"))
        .w_full()
        .gap(8.0)
        .padding(12.0)
        .radius(t.radius_card)
        .fill(t.page_bg)
        .border(1.0, t.divider);

    card = card.child(
        row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(
                ui_text(filename.clone(), t, 13.5, 600.0, t.text)
                    .key(format!("download-name-{id}"))
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(
                ui_text(
                    status,
                    t,
                    11.5,
                    600.0,
                    if failed { t.danger } else { t.text_secondary },
                )
                .key(format!("download-status-{id}"))
                .truncate(),
            ),
    );
    if !host.is_empty() {
        card = card.child(
            ui_text(host, t, 11.5, 400.0, t.text_muted)
                .key(format!("download-url-{id}"))
                .truncate()
                .a11y_hidden(),
        );
    }

    let bar_radius = radius_for(t, 3.0);
    let (bar_value, bar_max) = match download.total_size {
        Some(total) if total > 0 => (download.downloaded_size.min(total) as f64, total as f64),
        None if download.status == DownloadStatus::Completed => (1.0, 1.0),
        _ => (0.0, 1.0),
    };
    let bar = row()
        .key(format!("download-progress-{id}"))
        .role("progressbar")
        .label(format!("Progress for {filename}"))
        .range_value(bar_value, 0.0, bar_max)
        .w_full()
        .h(6.0)
        .radius(bar_radius)
        .fill(t.control_hover)
        .clip_rounded(bar_radius)
        .child(
            el().w_frac(fraction)
                .h_full()
                .fill(if failed { t.danger } else { t.accent })
                .a11y_hidden(),
        );
    card = card.child(bar);

    let bytes = bytes_text(download);
    card = card.child(
        row()
            .key(format!("download-info-{id}"))
            .role("status")
            .label(format!("{bytes}, {percent}%"))
            .w_full()
            .gap(10.0)
            .center_y()
            .child(
                ui_text(bytes, t, 11.5, 400.0, t.text_muted)
                    .key(format!("download-bytes-{id}"))
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .a11y_hidden(),
            )
            .child(
                ui_text(format!("{percent}%"), t, 11.5, 600.0, t.text_secondary)
                    .key(format!("download-percent-{id}"))
                    .a11y_hidden(),
            ),
    );

    if let Some(error) = &download.error {
        card = card.child(
            ui_text(error.clone(), t, 12.0, 500.0, t.danger)
                .key(format!("download-error-{id}"))
                .role("alert")
                .label(error.clone())
                .wrap()
                .max_w(700.0),
        );
    }

    let mut actions = row()
        .key(format!("download-actions-{id}"))
        .w_full()
        .gap(6.0)
        .justify_end()
        .items_center();
    let focused = |key: String| s.focused_key.as_deref() == Some(key.as_str());
    match download.status {
        DownloadStatus::InProgress => {
            let pause_key = format!("download-pause-{id}");
            actions = actions.child(download_button(
                pause_key.clone(),
                "Pause",
                false,
                focused(pause_key),
                t,
                move |s, _tx| s.download_action(id, DownloadAction::Pause),
            ));
            let cancel_key = format!("download-cancel-{id}");
            actions = actions.child(download_button(
                cancel_key.clone(),
                "Cancel",
                false,
                focused(cancel_key),
                t,
                move |s, _tx| s.download_action(id, DownloadAction::Cancel),
            ));
        }
        DownloadStatus::Paused => {
            let resume_key = format!("download-resume-{id}");
            actions = actions.child(download_button(
                resume_key.clone(),
                "Resume",
                false,
                focused(resume_key),
                t,
                move |s, _tx| s.download_action(id, DownloadAction::Resume),
            ));
            let cancel_key = format!("download-cancel-{id}");
            actions = actions.child(download_button(
                cancel_key.clone(),
                "Cancel",
                false,
                focused(cancel_key),
                t,
                move |s, _tx| s.download_action(id, DownloadAction::Cancel),
            ));
        }
        DownloadStatus::Completed => {
            let destination = download.destination.clone();
            let open_key = format!("download-open-{id}");
            actions = actions.child(download_button(
                open_key.clone(),
                "Open",
                true,
                focused(open_key),
                t,
                move |s, _tx| s.open_download(&destination),
            ));
            let destination = download.destination.clone();
            let folder_key = format!("download-folder-{id}");
            actions = actions.child(download_button(
                folder_key.clone(),
                "Show in folder",
                false,
                focused(folder_key),
                t,
                move |s, _tx| s.show_download_in_folder(&destination),
            ));
            let remove_key = format!("download-remove-{id}");
            actions = actions.child(download_button(
                remove_key.clone(),
                "Remove",
                false,
                focused(remove_key),
                t,
                move |s, _tx| s.download_action(id, DownloadAction::Remove),
            ));
        }
        DownloadStatus::Canceled | DownloadStatus::Failed => {
            let retry_key = format!("download-retry-{id}");
            actions = actions.child(download_button(
                retry_key.clone(),
                "Retry",
                false,
                focused(retry_key),
                t,
                move |s, _tx| s.download_action(id, DownloadAction::Retry),
            ));
            let remove_key = format!("download-remove-{id}");
            actions = actions.child(download_button(
                remove_key.clone(),
                "Remove",
                false,
                focused(remove_key),
                t,
                move |s, _tx| s.download_action(id, DownloadAction::Remove),
            ));
        }
    }
    card.child(actions)
}

pub(crate) fn downloads_page(s: &State, t: &ThemeTokens, _tab: &TabState) -> El {
    let entries: Vec<&DownloadEntry> = s
        .downloads
        .entries
        .values()
        .filter(|entry| entry.is_private == s.private_window)
        .collect();
    let back_focused = s.focused_key.as_deref() == Some("downloads-back");
    let count_text = match entries.len() {
        0 => "No downloads".to_string(),
        1 => "1 download".to_string(),
        count => format!("{count} downloads"),
    };

    let mut page = col()
        .key("downloads-page")
        .role("region")
        .label("Downloads")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(t.page_card_bg)
        .padding(28.0 * t.spacing)
        .gap(16.0 * t.spacing);
    page = page.child(
        row()
            .key("downloads-header")
            .w_full()
            .gap(12.0)
            .center_y()
            .child(download_button(
                "downloads-back".to_string(),
                "Back",
                false,
                back_focused,
                t,
                |s, _tx| s.close_downloads_page(),
            ))
            .child(
                ui_text("Downloads", t, 22.0, 650.0, t.text)
                    .key("downloads-title")
                    .role("heading")
                    .grow(1.0),
            )
            .child(
                ui_text(count_text, t, 12.0, 500.0, t.text_muted)
                    .key("downloads-count")
                    .a11y_hidden(),
            ),
    );
    if let Some(error) = &s.downloads.open_error {
        page = page.child(
            ui_text(error.clone(), t, 12.5, 500.0, t.danger)
                .key("downloads-error")
                .role("alert")
                .wrap(),
        );
    }
    if entries.is_empty() {
        page = page.child(
            col()
                .key("downloads-empty")
                .w_full()
                .grow(1.0)
                .center()
                .gap(8.0)
                .child(
                    ui_text("No downloads yet", t, 15.0, 500.0, t.text_secondary)
                        .key("downloads-empty-text")
                        .role("status")
                        .label("No downloads yet"),
                )
                .child(
                    ui_text(
                        "Files you download will appear here.",
                        t,
                        12.5,
                        400.0,
                        t.text_muted,
                    )
                    .a11y_hidden(),
                ),
        );
    } else {
        let mut list = col()
            .key("downloads-list")
            .role("list")
            .label("Downloads")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(8.0)
            .scroll(ScrollSpec::default());
        for entry in entries {
            list = list.child(download_row(s, t, entry));
        }
        page = page.child(list);
    }
    page
}
