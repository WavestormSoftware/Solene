//! Where a file goes, and which files go to a page. The desktop's own dialog
//! asks; Solene's dialog is there for desktops that have none.

use std::path::{Path, PathBuf};

use rune::{FileDialogFilesResult, FileDialogOptions, FileDialogResult, Tx};
use solene_core::{DownloadPathId, ViewId};
use solene_engine::{DownloadStatus, EngineCommand, FilePickerRequest};
use solene_services::filenames;

use crate::icons;
use crate::parts::tools::downloads_folder;
use crate::shell::on1;
use crate::state::{Notice, State};

pub(super) enum Ask {
    Save(DownloadPathId, String),
    Upload(FilePickerRequest),
}

/// The engine has a file and wants to know where it goes.
pub(crate) fn ask_path(s: &mut State, id: DownloadPathId, suggested: String) -> bool {
    if !s.config.on("downloads.ask") {
        match place(s, &suggested) {
            Ok(path) => {
                answer(s, id, Some(path));
                return false;
            }
            Err(error) => s.notify(
                Notice::new(format!("The downloads folder can't be used: {error}"))
                    .icon(&icons::CIRCLE_ALERT),
            ),
        }
    }
    s.parts.downloads.asks.push_back(Ask::Save(id, suggested));
    true
}

pub(crate) fn ask_files(s: &mut State, request: FilePickerRequest) -> bool {
    s.parts.downloads.asks.push_back(Ask::Upload(request));
    true
}

/// The page is gone. A dialog of the desktop that is open can't be closed; the
/// engine ignores what it answers.
pub(crate) fn forget_files(s: &mut State, view: ViewId) -> bool {
    s.parts
        .downloads
        .asks
        .retain(|ask| !matches!(ask, Ask::Upload(request) if request.view_id == view));
    s.prune_file_prompts(view)
}

/// A free name in the downloads folder. The engine checks again when it moves
/// the finished file there, so nothing is ever replaced.
fn place(s: &State, suggested: &str) -> Result<PathBuf, String> {
    let folder = downloads_folder(s).ok_or("there is no home folder")?;
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let taken = |path: &Path| {
        path.symlink_metadata().is_ok()
            || s.downloads.entries.values().any(|entry| {
                matches!(
                    entry.status,
                    DownloadStatus::InProgress | DownloadStatus::Paused
                ) && Path::new(&entry.destination) == path
            })
    };
    let name = name_of(suggested);
    (0..10_000)
        .map(|count| folder.join(filenames::numbered(&name, count)))
        .find(|path| !taken(path))
        .ok_or_else(|| "too many files with this name".to_string())
}

fn name_of(suggested: &str) -> String {
    let name = Path::new(suggested).file_name().unwrap_or_default();
    let name = filenames::sanitize(&name.to_string_lossy());
    if name.is_empty() {
        "download".into()
    } else {
        name
    }
}

fn answer(s: &mut State, path_id: DownloadPathId, path: Option<PathBuf>) {
    let path = path.and_then(|path| path.to_str().map(str::to_string));
    s.tell(|request_id| EngineCommand::AnswerDownloadPath {
        request_id,
        path_id,
        path,
    });
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    if s.parts.downloads.asking {
        return;
    }
    let Some(ask) = s.parts.downloads.asks.pop_front() else {
        return;
    };
    s.parts.downloads.asking = true;
    let mut options = FileDialogOptions::new();
    match ask {
        Ask::Save(id, suggested) => {
            options.title = "Save file".into();
            options.directory = downloads_folder(s).filter(|folder| folder.is_dir());
            options.file_name = Some(name_of(&suggested));
            tx.save_file(
                options,
                on1(move |s: &mut State, result: FileDialogResult, _: &mut Tx| {
                    s.parts.downloads.asking = false;
                    match result {
                        Ok(path) => answer(s, id, path),
                        Err(_) => {
                            s.show_download_path_prompt(id, suggested.clone());
                        }
                    }
                }),
            );
        }
        Ask::Upload(request) => {
            options.title = if request.allow_multiple {
                "Choose files".into()
            } else {
                "Choose a file".into()
            };
            let endings = endings(&request.accepted_types);
            if !endings.is_empty() {
                let endings: Vec<&str> = endings.iter().map(String::as_str).collect();
                options = options.filter("Accepted files", &endings);
                options.filters.push(("All files".into(), vec!["*".into()]));
            }
            let picked =
                |s: &mut State, request: FilePickerRequest, files: FileDialogFilesResult| {
                    s.parts.downloads.asking = false;
                    let Ok(files) = files else {
                        s.on_file_picker_requested(request);
                        return;
                    };
                    let paths = files
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|path| path.to_str().map(str::to_string))
                        .collect();
                    s.tell(|request_id| EngineCommand::AnswerFilePicker {
                        request_id,
                        picker_id: request.picker_id,
                        paths,
                    });
                };
            if request.allow_multiple {
                tx.open_files(
                    options,
                    on1(move |s: &mut State, files, _: &mut Tx| picked(s, request.clone(), files)),
                );
            } else {
                tx.open_file(
                    options,
                    on1(move |s: &mut State, file: FileDialogResult, _: &mut Tx| {
                        let files = file.map(|file| file.map(|file| vec![file]));
                        picked(s, request.clone(), files);
                    }),
                );
            }
        }
    }
}

/// `image/*,.pdf` as file endings. Empty when any file will do or the page
/// names a type we don't know: a filter must not hide the right file.
fn endings(accepted: &str) -> Vec<String> {
    let mut all = Vec::new();
    for part in accepted.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let known: &[&str] = match part.to_ascii_lowercase().as_str() {
            "image/*" => &[
                "png", "jpg", "jpeg", "gif", "webp", "svg", "avif", "bmp", "heic", "tif", "tiff",
            ],
            "video/*" => &["mp4", "webm", "mkv", "mov", "avi", "m4v"],
            "audio/*" => &["mp3", "ogg", "opus", "flac", "wav", "m4a", "aac"],
            "image/png" => &["png"],
            "image/jpeg" => &["jpg", "jpeg"],
            "application/pdf" => &["pdf"],
            "text/plain" => &["txt"],
            other => {
                let Some(ending) = other.strip_prefix('.').filter(|ending| {
                    !ending.is_empty() && ending.chars().all(|ch| ch.is_ascii_alphanumeric())
                }) else {
                    return Vec::new();
                };
                all.push(ending.to_string());
                continue;
            }
        };
        all.extend(known.iter().map(|ending| (*ending).to_string()));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_only_appears_when_every_type_is_known() {
        assert_eq!(endings(".pdf, .TXT"), ["pdf", "txt"]);
        assert!(endings("image/*").contains(&"webp".to_string()));
        assert!(endings("").is_empty());
        assert!(endings("image/png,application/x-odd").is_empty());
    }

    #[test]
    fn a_page_can_not_choose_a_folder() {
        assert_eq!(name_of("/home/me/Downloads/a.txt"), "a.txt");
        for odd in ["", "/", "..", "../.."] {
            let name = name_of(odd);
            assert!(
                !name.contains('/') && name != ".." && !name.is_empty(),
                "{odd}"
            );
        }
    }
}
