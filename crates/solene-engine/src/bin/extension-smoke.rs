//! Small real-engine extension smoke harness used while developing Phase 4.
//!
//! Usage:
//!   extension-smoke list <profile-dir> [--private]
//!   extension-smoke install <profile-dir> <xpi-or-dir> [--allow-unsigned] [--reject]
//!   extension-smoke restart <profile-dir> <xpi-or-dir> [--allow-unsigned]

use solene_core::RequestId;
use solene_engine::real::{RealEngine, RealEngineMode, RealEngineOptions};
use solene_engine::{Engine, EngineCommand, EngineEvent};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn next_request() -> RequestId {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    RequestId::new(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

fn make_engine(profile: &Path, private: bool) -> Result<RealEngine, String> {
    let options = RealEngineOptions {
        sdk_directory: None,
        profile_directory: Some(profile.to_path_buf()),
        mode: RealEngineMode::Normal,
        private_profile: private,
        ..Default::default()
    };
    RealEngine::with_options(options).map_err(|error| format!("engine create failed: {error}"))
}

fn print_event(event: &EngineEvent) {
    match event {
        EngineEvent::Reply { request_id, reply } => {
            println!("reply {}: {:?}", request_id.get(), reply)
        }
        EngineEvent::ExtensionsChanged { change } => println!("extensions_changed {change}"),
        EngineEvent::ExtensionsState { request_id, json } => {
            println!("extensions_state {}: {}", request_id.get(), json)
        }
        EngineEvent::ExtensionInstallPrompt { prompt_id, json } => {
            println!("install_prompt {prompt_id}: {json}")
        }
        EngineEvent::ExtensionPermissionPrompt { prompt_id, json } => {
            println!("permission_prompt {prompt_id}: {json}")
        }
        EngineEvent::ExtensionPermissionClosed { prompt_id } => {
            println!("permission_closed {prompt_id}")
        }
        EngineEvent::ExtensionNotice { title, text } => {
            println!("notice: {title} — {text}")
        }
        EngineEvent::ExtensionWindowRequest { request_id, json } => {
            println!("window_request {request_id}: {json}")
        }
        other => println!("event: {other:?}"),
    }
}

fn drain_for(engine: &RealEngine, seconds: u64) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline {
        let events = engine.drain_events(128);
        if events.is_empty() {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        for event in events {
            print_event(&event);
        }
    }
}

fn wait_state(engine: &RealEngine, request_id: RequestId, timeout: Duration) -> Option<String> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        for event in engine.drain_events(256) {
            match event {
                EngineEvent::ExtensionsState {
                    request_id: id,
                    json,
                } if id == request_id => return Some(json),
                other => print_event(&other),
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

fn list_json(engine: &RealEngine) -> Option<String> {
    let id = next_request();
    engine
        .send(EngineCommand::ExtensionsList {
            request_id: id,
            view_id: None,
        })
        .ok()?;
    wait_state(engine, id, Duration::from_secs(5))
}

fn set_allow_unsigned(engine: &RealEngine, allow: bool) -> Result<(), String> {
    let id = next_request();
    engine
        .send(EngineCommand::ExtensionSetAllowUnsigned {
            request_id: id,
            enabled: allow,
        })
        .map_err(|error| format!("allow unsigned failed: {error}"))?;
    std::thread::sleep(Duration::from_millis(200));
    Ok(())
}

fn install(engine: &RealEngine, path: &str, reject: bool) -> Result<Option<String>, String> {
    let id = next_request();
    engine
        .send(EngineCommand::ExtensionInstall {
            request_id: id,
            path: path.to_string(),
            unattended: false,
        })
        .map_err(|error| format!("install failed: {error}"))?;
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut prompt_id = None;
    let mut saw_notice = false;
    while Instant::now() < deadline {
        for event in engine.drain_events(256) {
            print_event(&event);
            match event {
                EngineEvent::ExtensionInstallPrompt { prompt_id: id, .. } => {
                    prompt_id = Some(id);
                }
                EngineEvent::ExtensionNotice { .. } => {
                    saw_notice = true;
                }
                _ => {}
            }
        }
        if let Some(prompt_id) = prompt_id.take() {
            let answer_id = next_request();
            engine
                .send(EngineCommand::AnswerExtensionInstall {
                    request_id: answer_id,
                    prompt_id,
                    accept: !reject,
                })
                .map_err(|error| format!("answer failed: {error}"))?;
            drain_for(engine, 2);
            return Ok(list_json(engine));
        }
        if saw_notice && !reject {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    drain_for(engine, 1);
    Ok(list_json(engine))
}

fn first_string_after(json: &str, marker: &str) -> Option<String> {
    let start = json.find(marker)? + marker.len();
    let rest = &json[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn create_view(engine: &RealEngine) -> Result<solene_core::ViewId, String> {
    let id = next_request();
    engine
        .send(EngineCommand::CreateView {
            request_id: id,
            options: solene_engine::CreateViewOptions {
                url: "about:blank".to_string(),
                viewport: solene_engine::ViewportSize::new(1000, 700, 1.0),
                private: false,
                opener: None,
                state: None,
            },
        })
        .map_err(|e| format!("create view failed: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        for event in engine.drain_events(256) {
            if let EngineEvent::Reply {
                request_id,
                reply: Ok(solene_engine::EngineReply::ViewCreated { view_id }),
            } = event
                && request_id == id
            {
                return Ok(view_id);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err("view created reply timed out".to_string())
}

fn send_window_report(engine: &RealEngine, view_id: solene_core::ViewId) -> Result<(), String> {
    let json = format!(
        r#"{{"window_key":1,"is_popup":false,"state":"normal","focused":true,"is_closing":false,"bounds":{{"x":0,"y":0,"width":1280,"height":800}},"view_ids":[{}],"current_index":0,"moved_view_id":null,"is_private":false}}"#,
        view_id.get()
    );
    let id = next_request();
    engine
        .send(EngineCommand::ExtensionWindowReport {
            request_id: id,
            json,
        })
        .map_err(|e| format!("window report failed: {e}"))?;
    drain_for(engine, 1);
    Ok(())
}

fn state_for_view(engine: &RealEngine, view_id: solene_core::ViewId) -> Option<String> {
    let id = next_request();
    engine
        .send(EngineCommand::ExtensionsList {
            request_id: id,
            view_id: Some(view_id),
        })
        .ok()?;
    wait_state(engine, id, Duration::from_secs(5))
}

fn json_bool(json: &str, key: &str) -> Option<bool> {
    let needle = format!("\"{key}\":");
    let start = json.find(&needle)? + needle.len();
    let rest = &json[start..];
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn manage_mode(profile: &std::path::Path, path: &str, allow_unsigned: bool) -> Result<(), String> {
    std::fs::create_dir_all(profile).map_err(|e| format!("profile dir: {e}"))?;
    let engine = make_engine(profile, false)?;
    drain_for(&engine, 1);
    if allow_unsigned {
        set_allow_unsigned(&engine, true)?;
    }
    let state = install(&engine, path, false)?.ok_or("no state after install")?;
    let ext_id = first_string_after(&state, r#""extensions":[{"id":""#).ok_or("no extension id")?;

    let id = next_request();
    engine
        .send(EngineCommand::ExtensionSetPinned {
            request_id: id,
            extension_id: ext_id.clone(),
            pinned: false,
        })
        .map_err(|e| e.to_string())?;
    drain_for(&engine, 1);
    let state = list_json(&engine).ok_or("no state after unpin")?;
    println!(
        "after_unpin: pinned={:?} toolbar_empty={}",
        json_bool(&state, "pinned"),
        state.contains("\"toolbar\":[]")
    );

    let id = next_request();
    engine
        .send(EngineCommand::ExtensionSetPinned {
            request_id: id,
            extension_id: ext_id.clone(),
            pinned: true,
        })
        .map_err(|e| e.to_string())?;
    drain_for(&engine, 1);

    let id = next_request();
    engine
        .send(EngineCommand::ExtensionSetPrivateAllowed {
            request_id: id,
            extension_id: ext_id.clone(),
            allowed: true,
        })
        .map_err(|e| e.to_string())?;
    drain_for(&engine, 1);
    let state = list_json(&engine).ok_or("no state after private")?;
    println!(
        "after_private_allow: private_allowed={:?}",
        json_bool(&state, "private_allowed")
    );

    let id = next_request();
    engine
        .send(EngineCommand::ExtensionSetEnabled {
            request_id: id,
            extension_id: ext_id.clone(),
            enabled: false,
        })
        .map_err(|e| e.to_string())?;
    drain_for(&engine, 1);
    let state = list_json(&engine).ok_or("no state after disable")?;
    println!(
        "after_disable: enabled={:?} loaded={:?}",
        json_bool(&state, "enabled"),
        json_bool(&state, "loaded")
    );

    let id = next_request();
    engine
        .send(EngineCommand::ExtensionSetEnabled {
            request_id: id,
            extension_id: ext_id.clone(),
            enabled: true,
        })
        .map_err(|e| e.to_string())?;
    drain_for(&engine, 1);

    if allow_unsigned {
        set_allow_unsigned(&engine, false)?;
        drain_for(&engine, 1);
        let state = list_json(&engine).ok_or("no state after unsigned off")?;
        println!(
            "after_unsigned_off: allowed={:?} blocked={:?} loaded={:?}",
            json_bool(&state, "allow_unsigned"),
            json_bool(&state, "blocked"),
            json_bool(&state, "loaded")
        );
        set_allow_unsigned(&engine, true)?;
        drain_for(&engine, 1);
    }

    let id = next_request();
    engine
        .send(EngineCommand::ExtensionRemove {
            request_id: id,
            extension_id: ext_id.clone(),
        })
        .map_err(|e| e.to_string())?;
    drain_for(&engine, 1);
    let state = list_json(&engine).ok_or("no state after remove")?;
    println!("after_remove: still_listed={}", state.contains(&ext_id));
    let _ = engine.shutdown();
    Ok(())
}

fn popup_mode(
    profile: &std::path::Path,
    path: &str,
    allow_unsigned: bool,
    sidebar: bool,
    options: bool,
    close_view: bool,
) -> Result<(), String> {
    std::fs::create_dir_all(profile).map_err(|e| format!("profile dir: {e}"))?;
    let engine = make_engine(profile, false)?;
    drain_for(&engine, 1);
    if allow_unsigned {
        set_allow_unsigned(&engine, true)?;
    }
    let state = install(&engine, path, false)?.ok_or("no state after install")?;
    let ext_id = first_string_after(&state, r#""toolbar":[{"extension_id":""#)
        .or_else(|| first_string_after(&state, r#""extensions":[{"id":""#))
        .ok_or("no extension id after install")?;
    println!("installed_extension: {ext_id}");
    let view_id = create_view(&engine)?;
    println!("created_view: {}", view_id.get());
    send_window_report(&engine, view_id)?;
    let state = state_for_view(&engine, view_id).ok_or("no view state")?;
    println!("view_state_before: {state}");
    let id = next_request();
    if options {
        engine
            .send(EngineCommand::ExtensionOpenOptions {
                request_id: id,
                view_id,
                extension_id: ext_id.clone(),
            })
            .map_err(|e| format!("open options failed: {e}"))?;
        drain_for(&engine, 4);
        let _ = engine.shutdown();
        return Ok(());
    } else if sidebar {
        engine
            .send(EngineCommand::ExtensionToggleSidebar {
                request_id: id,
                view_id,
                extension_id: ext_id.clone(),
            })
            .map_err(|e| format!("toggle sidebar failed: {e}"))?;
    } else {
        engine
            .send(EngineCommand::ExtensionClickAction {
                request_id: id,
                view_id,
                extension_id: ext_id.clone(),
            })
            .map_err(|e| format!("click failed: {e}"))?;
    }
    drain_for(&engine, 4);
    let state = state_for_view(&engine, view_id).ok_or("no state after action")?;
    println!("view_state_after: {state}");
    if close_view {
        let marker = if sidebar {
            r#""sidebar":{"view_id":"#
        } else {
            r#""popup":{"view_id":"#
        };
        if let Some(pos) = state.find(marker) {
            let rest = &state[pos + marker.len()..];
            if let Some(end) = rest.find(|c: char| !c.is_ascii_digit())
                && let Ok(aux_id) = rest[..end].parse::<u64>()
                && aux_id != 0
            {
                let id = next_request();
                let _ = engine.send(EngineCommand::CloseView {
                    request_id: id,
                    view_id: solene_core::ViewId::new(aux_id),
                });
                drain_for(&engine, 1);
                let state = state_for_view(&engine, view_id).ok_or("no state after close view")?;
                println!("view_state_closed: {state}");
            }
        }
    } else if !sidebar {
        let id = next_request();
        let _ = engine.send(EngineCommand::ExtensionClosePopup {
            request_id: id,
            view_id,
        });
        drain_for(&engine, 1);
        let state = state_for_view(&engine, view_id).ok_or("no state after close")?;
        println!("view_state_closed: {state}");
    }
    let _ = engine.shutdown();
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!(
            "usage: extension-smoke <list|install|restart> <profile-dir> [path] [--allow-unsigned] [--reject] [--private]"
        );
        std::process::exit(2);
    }
    let mode = args[0].as_str();
    let profile = PathBuf::from(&args[1]);
    let flags: Vec<&str> = args
        .iter()
        .skip(if mode == "list" { 2 } else { 3 })
        .map(String::as_str)
        .collect();
    let private = flags.contains(&"--private");
    let allow_unsigned = flags.contains(&"--allow-unsigned");
    let reject = flags.contains(&"--reject");
    let path = args.get(2).cloned();

    let result: Result<(), String> = (|| {
        if profile.exists() && mode == "restart" && flags.contains(&"--fresh") {
            std::fs::remove_dir_all(&profile).map_err(|e| format!("clean profile: {e}"))?;
        }
        std::fs::create_dir_all(&profile).map_err(|e| format!("profile dir: {e}"))?;
        match mode {
            "manage" => {
                let path = path.ok_or("missing extension path")?;
                return manage_mode(&profile, &path, flags.contains(&"--allow-unsigned"));
            }
            "popup" | "sidebar" => {
                let path = path.ok_or("missing extension path")?;
                return popup_mode(
                    &profile,
                    &path,
                    flags.contains(&"--allow-unsigned"),
                    mode == "sidebar",
                    flags.contains(&"--options"),
                    flags.contains(&"--closeview"),
                );
            }
            "list" => {
                let engine = make_engine(&profile, private)?;
                drain_for(&engine, 1);
                if let Some(json) = list_json(&engine) {
                    println!("final_state: {json}");
                }
                let _ = engine.shutdown();
            }
            "install" | "restart" => {
                let path = path.ok_or("missing extension path")?;
                let engine = make_engine(&profile, private)?;
                drain_for(&engine, 1);
                if allow_unsigned {
                    set_allow_unsigned(&engine, true)?;
                }
                if let Some(json) = install(&engine, &path, reject)? {
                    println!("final_state: {json}");
                }
                if mode == "restart" {
                    let _ = engine.shutdown();
                    std::thread::sleep(Duration::from_millis(300));
                    let engine = make_engine(&profile, private)?;
                    drain_for(&engine, 2);
                    if let Some(json) = list_json(&engine) {
                        println!("restart_state: {json}");
                    }
                    let _ = engine.shutdown();
                } else {
                    let _ = engine.shutdown();
                }
            }
            other => return Err(format!("unknown mode {other}")),
        }
        Ok(())
    })();
    if let Err(error) = result {
        eprintln!("extension-smoke failed: {error}");
        std::process::exit(1);
    }
}
