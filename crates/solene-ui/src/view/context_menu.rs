//! Page context menu overlay. Owned by the find/zoom/menus builder.

use rune::{Color, Cx, El, Tx, col, el, row};

use solene_core::{SidebarSide, ViewId};
use solene_engine::{ContextMenuAction, ContextMenuKind, ContextMenuRequested};

use crate::shell::Shell;
use crate::state::{State, TOOLBAR_HEIGHT, engine_search};
use crate::theme::ThemeTokens;
use crate::view::widgets::{focus_border, ui_text};

const MENU_WIDTH: f32 = 236.0;
const ITEM_HEIGHT: f32 = 30.0;
const SEPARATOR_HEIGHT: f32 = 7.0;
const MENU_PADDING: f32 = 6.0;

#[derive(Clone)]
enum Action {
    OpenNewTab(String),
    CopyText(String),
    Download { url: String, prompt: bool },
    EngineCommand(ContextMenuAction),
    Back,
    Forward,
    Reload,
    Cut,
    Copy,
    Paste,
    SearchSelection(String),
    OpenOtherBrowser,
    ExtensionMenuClick(u64),
}

struct Entry {
    key: String,
    label: String,
    enabled: bool,
    action: Action,
}

enum RowEntry {
    Item(Entry),
    Separator,
}

fn item(key: impl Into<String>, label: impl Into<String>, enabled: bool, action: Action) -> Entry {
    Entry {
        key: key.into(),
        label: label.into(),
        enabled,
        action,
    }
}

#[derive(Debug, Clone)]
struct ParsedExtensionMenuItem {
    id: u64,
    parent_id: Option<u64>,
    item_type: String,
    title: String,
    enabled: bool,
    checked: bool,
}

#[derive(Debug, Clone)]
struct ParsedExtensionMenu {
    extension_name: String,
    items: Vec<ParsedExtensionMenuItem>,
}

fn parse_extension_menus(json: &str) -> Vec<ParsedExtensionMenu> {
    let Ok(serde_json::Value::Array(menus)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut total_items = 0usize;
    for menu in menus.iter().take(32) {
        let extension_name = menu
            .get("extension_name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let Some(items_arr) = menu.get("items").and_then(serde_json::Value::as_array) else {
            continue;
        };
        let mut items = Vec::new();
        for raw in items_arr {
            if total_items >= 200 {
                break;
            }
            let Some(id) = raw.get("id").and_then(serde_json::Value::as_u64) else {
                continue;
            };
            if id == 0 {
                continue;
            }
            let parent_id = raw.get("parent_id").and_then(serde_json::Value::as_u64);
            let item_type = raw
                .get("type")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("normal")
                .to_string();
            let title = raw
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let enabled = raw
                .get("enabled")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
            let checked = raw
                .get("checked")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            items.push(ParsedExtensionMenuItem {
                id,
                parent_id,
                item_type,
                title,
                enabled,
                checked,
            });
            total_items += 1;
        }
        if !items.is_empty() {
            out.push(ParsedExtensionMenu {
                extension_name,
                items,
            });
        }
    }
    out
}

fn push_group(rows: &mut Vec<RowEntry>, group: Vec<Entry>) {
    if group.is_empty() {
        return;
    }
    if !rows.is_empty() {
        rows.push(RowEntry::Separator);
    }
    rows.extend(group.into_iter().map(RowEntry::Item));
}

fn snippet(text: &str, max_chars: usize) -> String {
    let mut out = String::new();
    for (index, ch) in text.chars().enumerate() {
        if index >= max_chars {
            out.push('…');
            break;
        }
        if ch == '\n' || ch == '\r' {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

fn menu_entries(s: &State, request: &ContextMenuRequested) -> Vec<RowEntry> {
    let mut rows = Vec::new();
    let selected = request
        .selected_text
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());

    if let Some(selected_text) = selected {
        let (engine, _) = engine_search(&s.config);
        let mut group = vec![
            item(
                "ctx-copy-selection",
                "Copy selected text",
                true,
                Action::CopyText(selected_text.to_string()),
            ),
            item(
                "ctx-search-selection",
                format!("Search {engine} for “{}”", snippet(selected_text, 32)),
                true,
                Action::SearchSelection(selected_text.to_string()),
            ),
        ];
        if request.is_editable {
            group.push(item("ctx-cut", "Cut", true, Action::Cut));
            group.push(item("ctx-copy", "Copy", true, Action::Copy));
            group.push(item("ctx-paste", "Paste", true, Action::Paste));
            group.push(item(
                "ctx-select-all",
                "Select all",
                true,
                Action::EngineCommand(ContextMenuAction::SelectAll),
            ));
        }
        push_group(&mut rows, group);
    } else if request.is_editable {
        push_group(
            &mut rows,
            vec![
                item("ctx-cut", "Cut", true, Action::Cut),
                item("ctx-copy", "Copy", true, Action::Copy),
                item("ctx-paste", "Paste", true, Action::Paste),
                item(
                    "ctx-select-all",
                    "Select all",
                    true,
                    Action::EngineCommand(ContextMenuAction::SelectAll),
                ),
            ],
        );
    }

    let link_url = request
        .link_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty());
    if let Some(link_url) = link_url {
        push_group(
            &mut rows,
            vec![
                item(
                    "ctx-open-link-new-tab",
                    "Open link in new tab",
                    true,
                    Action::OpenNewTab(link_url.to_string()),
                ),
                item(
                    "ctx-copy-link",
                    "Copy link address",
                    true,
                    Action::CopyText(link_url.to_string()),
                ),
                item(
                    "ctx-download-link",
                    "Download link",
                    true,
                    Action::Download {
                        url: link_url.to_string(),
                        prompt: false,
                    },
                ),
                item(
                    "ctx-save-link",
                    "Save link as…",
                    true,
                    Action::Download {
                        url: link_url.to_string(),
                        prompt: true,
                    },
                ),
            ],
        );
    }

    if request.kind == ContextMenuKind::Image {
        let mut group = Vec::new();
        if request.image_can_be_copied {
            group.push(item(
                "ctx-copy-image",
                "Copy image",
                true,
                Action::EngineCommand(ContextMenuAction::CopyImage),
            ));
        }
        if let Some(image_url) = request
            .page_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
        {
            group.push(item(
                "ctx-open-image-new-tab",
                "Open image in new tab",
                true,
                Action::OpenNewTab(image_url.to_string()),
            ));
            group.push(item(
                "ctx-save-image",
                "Save image…",
                true,
                Action::Download {
                    url: image_url.to_string(),
                    prompt: true,
                },
            ));
        }
        push_group(&mut rows, group);
    }

    if request.kind == ContextMenuKind::Media || request.has_media {
        push_group(
            &mut rows,
            vec![
                item(
                    "ctx-media-play",
                    "Play/Pause",
                    true,
                    Action::EngineCommand(ContextMenuAction::MediaTogglePlay),
                ),
                item(
                    "ctx-media-mute",
                    "Mute",
                    true,
                    Action::EngineCommand(ContextMenuAction::MediaToggleMute),
                ),
                item(
                    "ctx-media-controls",
                    "Show controls",
                    true,
                    Action::EngineCommand(ContextMenuAction::MediaToggleControls),
                ),
                item(
                    "ctx-media-loop",
                    "Loop",
                    true,
                    Action::EngineCommand(ContextMenuAction::MediaToggleLoop),
                ),
                item(
                    "ctx-media-statistics",
                    "Media statistics",
                    true,
                    Action::EngineCommand(ContextMenuAction::MediaToggleStatistics),
                ),
                item(
                    "ctx-media-pip",
                    "Picture in picture",
                    true,
                    Action::EngineCommand(ContextMenuAction::MediaTogglePictureInPicture),
                ),
                item(
                    "ctx-media-fullscreen",
                    "Fullscreen",
                    true,
                    Action::EngineCommand(ContextMenuAction::MediaToggleFullscreen),
                ),
            ],
        );
    }

    if request.kind == ContextMenuKind::Page {
        let (can_back, can_forward) = s.history();
        push_group(
            &mut rows,
            vec![
                item("ctx-back", "Back", can_back, Action::Back),
                item("ctx-forward", "Forward", can_forward, Action::Forward),
                item("ctx-reload", "Reload", s.can_reload(), Action::Reload),
            ],
        );
        let mut group = Vec::new();
        let page_url = request
            .page_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_string)
            .or_else(|| s.external_page_url());
        if let Some(page_url) = page_url {
            group.push(item(
                "ctx-copy-page-url",
                "Copy page address",
                true,
                Action::CopyText(page_url),
            ));
        }
        group.push(item(
            "ctx-open-other-browser",
            "Open page in another browser",
            s.external_page_url().is_some(),
            Action::OpenOtherBrowser,
        ));
        push_group(&mut rows, group);
    }

    if let Some(raw_menus) = request.extension_menus_json.as_deref() {
        for menu in parse_extension_menus(raw_menus) {
            let parent_ids: std::collections::HashSet<u64> = menu
                .items
                .iter()
                .filter_map(|item| item.parent_id)
                .collect();
            let mut started_group = false;
            for ext_item in &menu.items {
                if ext_item.item_type == "separator" {
                    if started_group && !matches!(rows.last(), Some(RowEntry::Separator)) {
                        rows.push(RowEntry::Separator);
                    }
                    continue;
                }
                if !started_group {
                    if !rows.is_empty() && !matches!(rows.last(), Some(RowEntry::Separator)) {
                        rows.push(RowEntry::Separator);
                    }
                    started_group = true;
                }
                let is_submenu_parent = parent_ids.contains(&ext_item.id);
                let mut label = if ext_item.title.is_empty() {
                    if menu.extension_name.is_empty() {
                        "Extension action".to_string()
                    } else {
                        menu.extension_name.clone()
                    }
                } else {
                    ext_item.title.clone()
                };
                if ext_item.checked
                    && (ext_item.item_type == "checkbox" || ext_item.item_type == "radio")
                {
                    label = format!("✓ {label}");
                }
                if ext_item.parent_id.is_some() {
                    label = format!("  {label}");
                } else if !menu.extension_name.is_empty()
                    && menu.items.len() == 1
                    && !label.contains(&menu.extension_name)
                {
                    label = format!("{}: {label}", menu.extension_name);
                }
                rows.push(RowEntry::Item(item(
                    format!("ctx-ext-{}", ext_item.id),
                    label,
                    ext_item.enabled && !is_submenu_parent,
                    Action::ExtensionMenuClick(ext_item.id),
                )));
            }
        }
    }

    rows
}

fn separator(t: &ThemeTokens) -> El {
    row()
        .w_full()
        .h(SEPARATOR_HEIGHT)
        .center_y()
        .px(2.0)
        .child(el().w_full().h(1.0).fill(t.divider).a11y_hidden())
}

fn perform(s: &mut State, tx: &mut Tx, action: &Action, view_id: ViewId) {
    match action {
        Action::OpenNewTab(url) => s.open_url_in_new_tab(url),
        Action::CopyText(text) => tx.copy(text.clone()),
        Action::Download { url, prompt } => {
            s.context_download(view_id, url.clone(), *prompt);
        }
        Action::EngineCommand(action) => s.context_menu_action(view_id, *action),
        Action::Back => s.go_back(),
        Action::Forward => s.go_forward(),
        Action::Reload => s.reload_or_stop(),
        Action::Cut => s.request_page_cut(),
        Action::Copy => s.request_page_copy(),
        Action::Paste => s.request_page_paste(tx),
        Action::SearchSelection(text) => s.search_in_new_tab(text),
        Action::OpenOtherBrowser => s.open_in_other_browser(),
        Action::ExtensionMenuClick(item_id) => s.extension_context_menu_click(view_id, *item_id),
    }
}

pub(crate) fn menu_item_keys(s: &State, request: &ContextMenuRequested) -> Vec<String> {
    menu_entries(s, request)
        .into_iter()
        .filter_map(|row| match row {
            RowEntry::Item(entry) if entry.enabled => Some(entry.key),
            _ => None,
        })
        .collect()
}

fn context_item(s: &State, t: &ThemeTokens, entry: Entry, view_id: ViewId) -> El {
    let focused = s.focused_key.as_deref() == Some(entry.key.as_str());
    let enabled = entry.enabled;
    let color = if enabled { t.text } else { t.text_muted };
    let hover = if enabled {
        t.control_hover
    } else {
        Color::TRANSPARENT
    };
    let press = if enabled {
        t.control_pressed
    } else {
        Color::TRANSPARENT
    };
    let label = entry.label.clone();
    let mut row = row()
        .key(entry.key)
        .role("menuitem")
        .label(label.clone())
        .h(ITEM_HEIGHT)
        .w_full()
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(t.radius_button)
        .fill(Color::TRANSPARENT)
        .hover(hover)
        .press(press)
        .focusable(enabled)
        .disabled(!enabled)
        .press_on_return()
        .child(
            ui_text(label, t, 12.5, 500.0, color)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .a11y_hidden(),
        );
    if enabled {
        let action = entry.action.clone();
        row = row.on_press(crate::shell::on(move |s: &mut State, tx: &mut Tx| {
            s.close_context_menu();
            perform(s, tx, &action, view_id);
        }));
    }
    focus_border(row, t, focused && enabled, None)
}

pub(crate) fn overlay(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> Option<El> {
    let request = s.find_zoom.context_menu.as_ref()?;
    let entries = menu_entries(s, request);
    let item_count = entries
        .iter()
        .filter(|entry| matches!(entry, RowEntry::Item(_)))
        .count() as f32;
    let separator_count = entries
        .iter()
        .filter(|entry| matches!(entry, RowEntry::Separator))
        .count() as f32;
    let height = MENU_PADDING * 2.0
        + item_count * ITEM_HEIGHT
        + separator_count * SEPARATOR_HEIGHT
        + (item_count + separator_count).max(1.0) * 2.0;
    let (win_w, win_h) = cx.window_size();

    let show_chrome = !s.config.layout.frameless || s.frameless_revealed;
    let sidebar_w = if show_chrome {
        s.effective_sidebar_width()
    } else {
        0.0
    };
    let offset_x = if show_chrome && s.config.layout.sidebar_side == SidebarSide::Left {
        sidebar_w
    } else {
        0.0
    };
    let offset_y = if show_chrome {
        TOOLBAR_HEIGHT + if s.config_error.is_some() { 30.0 } else { 0.0 }
    } else {
        0.0
    };
    // The page's own place counts: it can be the right half of a split.
    let (offset_x, offset_y) = s
        .page_rect(request.view_id)
        .map_or((offset_x, offset_y), |rect| (rect[0], rect[1]));
    let raw_x = offset_x + request.x.max(0) as f32;
    let raw_y = offset_y + request.y.max(0) as f32;
    let max_x = (win_w - MENU_WIDTH - 8.0).max(8.0);
    let max_y = (win_h - height - 8.0).max(8.0);
    let menu_x = raw_x.clamp(8.0, max_x);
    let menu_y = raw_y.clamp(8.0, max_y);

    let mut panel = col()
        .key("context-menu")
        .role("menu")
        .label("Context menu")
        .absolute(menu_x, menu_y)
        .w(MENU_WIDTH)
        .fill(t.page_card_bg)
        .border(1.0, t.page_card_border)
        .radius(t.radius_card)
        .padding(MENU_PADDING)
        .gap(2.0)
        .shadow(
            6.0,
            18.0,
            Color::BLACK.alpha(if t.dark { 0.45 } else { 0.14 }),
        )
        .on_escape(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
            s.close_context_menu()
        }));
    for entry in entries {
        match entry {
            RowEntry::Separator => panel = panel.child(separator(t)),
            RowEntry::Item(entry) => {
                panel = panel.child(context_item(s, t, entry, request.view_id));
            }
        }
    }

    Some(
        el().key("context-menu-scrim")
            .role("presentation")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .hit()
            .fill(t.page_bg.alpha(0.01))
            .on_background_press(crate::shell::on(|s: &mut State, _tx: &mut Tx| {
                s.close_context_menu()
            }))
            .child(panel),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use solene_core::ViewId;
    use solene_engine::{
        Engine, EngineCapabilities, EngineCommand, EngineError, EngineEvent, WakeCallback,
    };

    struct FakeEngine {
        commands: Arc<Mutex<Vec<EngineCommand>>>,
        events: Arc<Mutex<VecDeque<EngineEvent>>>,
    }

    impl Engine for FakeEngine {
        fn capabilities(&self) -> EngineCapabilities {
            EngineCapabilities {
                cpu_frames: true,
                dmabuf_frames: false,
                popups: true,
                crash_events: true,
            }
        }

        fn send(&self, command: EngineCommand) -> Result<(), EngineError> {
            self.commands.lock().unwrap().push(command);
            Ok(())
        }

        fn poll_event(&self) -> Option<EngineEvent> {
            self.events.lock().unwrap().pop_front()
        }

        fn set_wake_callback(&self, _callback: Option<WakeCallback>) {}

        fn shutdown(&self) -> Result<(), EngineError> {
            Ok(())
        }
    }

    fn setup() -> (Runtime<Shell>, Arc<Mutex<Vec<EngineCommand>>>) {
        let commands = Arc::new(Mutex::new(Vec::new()));
        let events = Arc::new(Mutex::new(VecDeque::new()));
        let engine = FakeEngine {
            commands: Arc::clone(&commands),
            events,
        };
        let state = State::for_test(Box::new(engine));
        let rt = Runtime::new(
            crate::shell::Shell::from(state),
            crate::shell::view,
            (1280.0, 800.0),
            Env::new(true, 1.0),
        );
        (rt, commands)
    }

    fn take_commands(commands: &Arc<Mutex<Vec<EngineCommand>>>) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn request(kind: ContextMenuKind) -> ContextMenuRequested {
        ContextMenuRequested {
            view_id: ViewId::new(4),
            kind,
            x: 60,
            y: 50,
            is_editable: false,
            link_url: None,
            page_url: None,
            selected_text: None,
            image_can_be_copied: false,
            image_mime_type: None,
            has_media: false,
            extension_menus_json: None,
        }
    }

    fn show(rt: &mut Runtime<Shell>, request: ContextMenuRequested) {
        rt.update(|s, _| {
            s.handle_engine_event(EngineEvent::ContextMenuRequested(request));
        });
        rt.frame(0.0);
    }

    fn click(rt: &mut Runtime<Shell>, key: &str) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
    }

    #[test]
    fn link_menu_items_and_actions() {
        let (mut rt, commands) = setup();
        let mut req = request(ContextMenuKind::Link);
        req.link_url = Some("https://example.com/link".to_string());
        req.page_url = Some("https://example.com/".to_string());
        show(&mut rt, req);
        for key in [
            "context-menu",
            "ctx-open-link-new-tab",
            "ctx-copy-link",
            "ctx-download-link",
            "ctx-save-link",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        assert!(rt.find("ctx-media-play").is_none());

        click(&mut rt, "ctx-copy-link");
        let copied = rt.take_copy_request().expect("copy request");
        assert_eq!(copied.content().text(), "https://example.com/link");
        assert!(rt.state.find_zoom.context_menu.is_none());

        // Download link (no path prompt).
        let mut req = request(ContextMenuKind::Link);
        req.link_url = Some("https://example.com/file.bin".to_string());
        show(&mut rt, req);
        click(&mut rt, "ctx-download-link");
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::DownloadUrl {
                view_id,
                url,
                prompt_for_path: false,
                ..
            }] if *view_id == ViewId::new(4) && url == "https://example.com/file.bin"
        ));

        // Save link as… asks for a path.
        let mut req = request(ContextMenuKind::Link);
        req.link_url = Some("https://example.com/file2.bin".to_string());
        show(&mut rt, req);
        click(&mut rt, "ctx-save-link");
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::DownloadUrl {
                url,
                prompt_for_path: true,
                ..
            }] if url == "https://example.com/file2.bin"
        ));

        // Open link in new tab.
        let before = rt.state.browser.tabs.len();
        let mut req = request(ContextMenuKind::Link);
        req.link_url = Some("https://example.com/opened".to_string());
        show(&mut rt, req);
        click(&mut rt, "ctx-open-link-new-tab");
        assert_eq!(rt.state.browser.tabs.len(), before + 1);
        assert_eq!(
            rt.state.browser.active_tab().map(|tab| tab.url.as_str()),
            Some("https://example.com/opened")
        );
    }

    #[test]
    fn image_and_media_menu_items_and_actions() {
        let (mut rt, commands) = setup();
        let mut req = request(ContextMenuKind::Image);
        req.page_url = Some("https://example.com/image.png".to_string());
        req.image_can_be_copied = true;
        req.image_mime_type = Some("image/png".to_string());
        req.link_url = Some("https://example.com/".to_string());
        show(&mut rt, req);
        for key in [
            "ctx-copy-image",
            "ctx-open-image-new-tab",
            "ctx-save-image",
            "ctx-open-link-new-tab",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        click(&mut rt, "ctx-copy-image");
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ContextMenuAction {
                view_id,
                action: ContextMenuAction::CopyImage,
                ..
            }] if *view_id == ViewId::new(4)
        ));
        let _ = rt.take_copy_request();

        let mut req = request(ContextMenuKind::Image);
        req.page_url = Some("https://example.com/image.png".to_string());
        show(&mut rt, req);
        click(&mut rt, "ctx-save-image");
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::DownloadUrl {
                url,
                prompt_for_path: true,
                ..
            }] if url == "https://example.com/image.png"
        ));

        let mut req = request(ContextMenuKind::Media);
        req.has_media = true;
        show(&mut rt, req);
        for key in [
            "ctx-media-play",
            "ctx-media-mute",
            "ctx-media-controls",
            "ctx-media-loop",
            "ctx-media-pip",
            "ctx-media-fullscreen",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }
        click(&mut rt, "ctx-media-mute");
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ContextMenuAction {
                action: ContextMenuAction::MediaToggleMute,
                ..
            }]
        ));
    }

    #[test]
    fn page_menu_edit_selection_and_escape() {
        let (mut rt, commands) = setup();
        let tab = rt.state.browser.active_tab_id().unwrap();
        if let Some(tab) = rt.state.browser.tab_mut(tab) {
            tab.url = "https://example.com/article".to_string();
            tab.navigation.load = solene_core::LoadState::Loaded;
        }
        let mut req = request(ContextMenuKind::Page);
        req.is_editable = true;
        req.selected_text = Some("hello world".to_string());
        req.page_url = Some("https://example.com/article".to_string());
        show(&mut rt, req);
        for key in [
            "ctx-copy-selection",
            "ctx-search-selection",
            "ctx-cut",
            "ctx-copy",
            "ctx-paste",
            "ctx-select-all",
            "ctx-back",
            "ctx-forward",
            "ctx-reload",
            "ctx-copy-page-url",
            "ctx-open-other-browser",
        ] {
            assert!(rt.find(key).is_some(), "missing {key}");
        }

        click(&mut rt, "ctx-copy-selection");
        let copied = rt.take_copy_request().expect("copy request");
        assert_eq!(copied.content().text(), "hello world");

        let mut req = request(ContextMenuKind::Page);
        req.is_editable = true;
        req.page_url = Some("https://example.com/article".to_string());
        show(&mut rt, req);
        click(&mut rt, "ctx-select-all");
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ContextMenuAction {
                action: ContextMenuAction::SelectAll,
                ..
            }]
        ));

        let mut req = request(ContextMenuKind::Page);
        req.selected_text = Some("hello world".to_string());
        req.page_url = Some("https://example.com/article".to_string());
        show(&mut rt, req);
        let before = rt.state.browser.tabs.len();
        click(&mut rt, "ctx-search-selection");
        assert_eq!(rt.state.browser.tabs.len(), before + 1);
        assert_eq!(
            rt.state.browser.active_tab().map(|tab| tab.url.as_str()),
            Some("https://duckduckgo.com/?q=hello%20world")
        );

        let mut req = request(ContextMenuKind::Page);
        req.page_url = Some("https://example.com/article".to_string());
        show(&mut rt, req);
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::NONE,
        });
        rt.frame(0.0);
        assert!(rt.state.find_zoom.context_menu.is_none());
        assert!(rt.find("context-menu").is_none());
    }

    #[test]
    fn exposed_menu_has_accessible_role_and_label() {
        let (mut rt, _commands) = setup();
        let req = request(ContextMenuKind::Page);
        show(&mut rt, req);
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("context-menu")
                && node
                    .label()
                    .is_some_and(|label| label.contains("Context menu"))
        }));
    }

    #[test]
    fn extension_context_menu_items_render_and_dispatch_click() {
        let (mut rt, commands) = setup();
        let mut req = request(ContextMenuKind::Page);
        req.page_url = Some("https://example.com/".to_string());
        req.extension_menus_json = Some(
            serde_json::json!([
                {
                    "extension_id": "demo@example",
                    "extension_name": "Demo Ext",
                    "items": [
                        {
                            "id": 77,
                            "parent_id": null,
                            "type": "checkbox",
                            "title": "Pin this page",
                            "enabled": true,
                            "checked": true
                        },
                        {
                            "id": 78,
                            "parent_id": null,
                            "type": "separator",
                            "title": "",
                            "enabled": true,
                            "checked": false
                        },
                        {
                            "id": 79,
                            "parent_id": null,
                            "type": "normal",
                            "title": "Disabled action",
                            "enabled": false,
                            "checked": false
                        }
                    ]
                }
            ])
            .to_string(),
        );
        show(&mut rt, req);
        assert!(rt.find("ctx-ext-77").is_some());
        assert!(rt.find("ctx-ext-79").is_some());
        let tree = rt.accessibility_tree();
        assert!(tree.nodes.iter().any(|(_, node)| {
            node.author_id() == Some("ctx-ext-77")
                && node
                    .label()
                    .is_some_and(|label| label.contains("✓ Pin this page"))
        }));
        let _ = take_commands(&commands);
        click(&mut rt, "ctx-ext-77");
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ExtensionContextMenuClick {
                view_id,
                item_id: 77,
                modifiers: 0,
                ..
            }] if *view_id == ViewId::new(4)
        ));
    }
}
