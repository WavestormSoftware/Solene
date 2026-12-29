//! Files go to the right folder, nothing is replaced, and the lists are true.

use rune::{Env, Runtime};
use solene_core::{DownloadPathId, FilePickerId, Value, ViewId};
use solene_engine::{DownloadAction, FilePickerRequest};

use super::*;
use crate::state::next_test_id;
use crate::state::tests::{CommandLog, fake_state, take_commands};

struct Folder(std::path::PathBuf);

impl Folder {
    fn new() -> Self {
        let name = format!("solene-downloads-{}-{}", std::process::id(), next_test_id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn file(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_string()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn window(folder: &Folder, ask: bool) -> (Runtime<Shell>, CommandLog) {
    let (mut s, log, _) = fake_state();
    s.config
        .set("downloads.folder", Value::text(folder.0.to_str().unwrap()));
    s.config.set("downloads.ask", Value::Bool(ask));
    let mut rt = Runtime::new(
        Shell::from(s),
        crate::shell::view,
        (1280.0, 800.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(crate::shell::poll);
    (rt, log)
}

fn wants_path(rt: &mut Runtime<Shell>, name: &str) {
    let event = EngineEvent::DownloadPathRequested {
        path_id: DownloadPathId::new(3),
        suggested_path: format!("/somewhere/else/{name}"),
    };
    rt.update(|s, _| {
        s.handle_engine_event(event);
    });
}

fn answers(log: &CommandLog) -> Vec<Option<String>> {
    take_commands(log)
        .into_iter()
        .filter_map(|command| match command {
            EngineCommand::AnswerDownloadPath { path, .. } => Some(path),
            _ => None,
        })
        .collect()
}

fn changed(rt: &mut Runtime<Shell>, change: DownloadChange, download: DownloadEntry) {
    rt.update(|s, _| {
        s.handle_engine_event(EngineEvent::DownloadChanged { change, download });
    });
}

fn entry(id: u64, path: String, status: DownloadStatus) -> DownloadEntry {
    DownloadEntry {
        id,
        url: "https://files.example/a".into(),
        destination: path,
        status,
        is_private: false,
        downloaded_size: 512,
        total_size: Some(1024),
        can_resume: true,
        can_retry: true,
        waiting_to_retry: false,
        bytes_per_second: 0,
        error: None,
    }
}

#[test]
fn a_file_gets_a_free_name_in_the_folder_without_a_question() {
    let folder = Folder::new();
    std::fs::write(folder.file("a.tar.gz"), "mine").unwrap();
    let (mut rt, log) = window(&folder, false);
    wants_path(&mut rt, "a.tar.gz");
    assert_eq!(answers(&log), [Some(folder.file("a (1).tar.gz"))]);
    // One that is still on its way counts too.
    let running = entry(1, folder.file("a (1).tar.gz"), DownloadStatus::InProgress);
    changed(&mut rt, DownloadChange::Added, running);
    wants_path(&mut rt, "a.tar.gz");
    assert_eq!(answers(&log), [Some(folder.file("a (2).tar.gz"))]);
    assert!(rt.file_dialog().is_none());
}

#[test]
fn asking_uses_the_dialog_of_the_desktop() {
    let folder = Folder::new();
    let (mut rt, log) = window(&folder, true);
    wants_path(&mut rt, "a.pdf");
    rt.frame(0.0);
    assert!(rt.file_dialog().is_some());
    assert!(answers(&log).is_empty());
    let chosen = folder.file("b.pdf");
    rt.resolve_file_dialog(Some(chosen.clone().into())).unwrap();
    rt.frame(0.1);
    assert_eq!(answers(&log), [Some(chosen)]);
    wants_path(&mut rt, "a.pdf");
    rt.frame(0.2);
    rt.resolve_file_dialog(None).unwrap();
    rt.frame(0.3);
    assert_eq!(answers(&log), [None]);
}

#[test]
fn an_upload_sends_the_chosen_file() {
    let folder = Folder::new();
    let (mut rt, log) = window(&folder, false);
    rt.update(|s, _| {
        s.handle_engine_event(EngineEvent::FilePickerRequested(FilePickerRequest {
            picker_id: FilePickerId::new(4),
            view_id: ViewId::new(1),
            allow_multiple: false,
            accepted_types: ".txt".into(),
        }));
    });
    rt.frame(0.0);
    let path = folder.file("a.txt");
    rt.resolve_file_dialog(Some(path.clone().into())).unwrap();
    rt.frame(0.1);
    assert!(take_commands(&log).iter().any(|command| matches!(
        command,
        EngineCommand::AnswerFilePicker { paths, .. } if *paths == [path.clone()]
    )));
}

#[test]
fn a_finished_file_is_kept_but_never_a_private_one() {
    let folder = Folder::new();
    let (mut rt, _log) = window(&folder, false);
    for (id, private) in [(1, false), (2, true)] {
        let mut one = entry(
            id,
            folder.file(&format!("{id}.txt")),
            DownloadStatus::InProgress,
        );
        one.is_private = private;
        changed(&mut rt, DownloadChange::Added, one.clone());
        one.status = DownloadStatus::Completed;
        changed(&mut rt, DownloadChange::Updated, one);
    }
    let kept = rt.state.store.downloads().list();
    assert_eq!(kept.len(), 1);
    assert!(kept[0].path.ends_with("1.txt"));
    // The page shows it once, although the engine and the store both know it.
    assert_eq!(list::items(&rt.state).len(), 1);
}

#[test]
fn the_panel_comes_by_itself_and_leaves_again() {
    let folder = Folder::new();
    let (mut rt, log) = window(&folder, false);
    rt.frame(0.0);
    assert!(rt.find(BUTTON).is_none(), "nothing to show yet");
    let one = entry(7, folder.file("a.bin"), DownloadStatus::InProgress);
    changed(&mut rt, DownloadChange::Added, one);
    rt.frame(1.0);
    rt.frame(1.4);
    assert!(rt.find("downloads-panel").is_some());
    let (x, y) = rt.find("panel-pause-7").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.5);
    assert!(take_commands(&log).iter().any(|command| matches!(
        command,
        EngineCommand::DownloadAction {
            download_id: 7,
            action: DownloadAction::Pause,
            ..
        }
    )));
    // It stays while the pointer is on it.
    rt.update(|s, tx| assert!(!poll(s, 40.0, tx)));
    rt.pointer_move(200.0, 700.0);
    rt.frame(1.6);
    assert!(!rt.state.parts.downloads.hovered);
    // The clock without a window runs from timer to timer.
    for step in 2..12 {
        rt.frame(f64::from(step));
    }
    assert!(rt.state.popover.is_none());
}

#[test]
fn the_page_lists_sorts_and_finds() {
    let folder = Folder::new();
    let (mut rt, _log) = window(&folder, false);
    rt.update(|s, _| list::scene(s));
    rt.frame(0.0);
    for key in [
        "downloads-page",
        "download-row-1",
        "download-pause-4",
        "download-resume-3",
        "download-retry-2",
        "download-folder-1",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    rt.update(|s, _| s.parts.downloads.find.text = "TIDE".into());
    rt.frame(0.1);
    assert!(rt.find("download-row-1").is_some());
    assert!(rt.find("download-row-4").is_none());
}
