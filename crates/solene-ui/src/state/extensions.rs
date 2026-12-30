//! WebExtensions state: installed extensions, toolbar actions, prompts,
//! popup/sidebar views, window reports and shortcut dispatch.

use super::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;

use solene_core::{RequestId, TabId, ViewId};
use solene_engine::{EngineCommand, MouseButtons};

pub(crate) const EXTENSIONS_URL: &str = "solene://extensions";
pub(crate) const EXTENSION_POPUP_SURFACE_KEY: &str = "extension-popup-surface";
pub(crate) const EXTENSION_SIDEBAR_SURFACE_KEY: &str = "extension-sidebar-surface";
const MAX_INSTALL_PATH_LEN: usize = 4096;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionPermissionGroup {
    pub(crate) heading: String,
    pub(crate) lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExtensionIconData {
    pub(crate) serial: u64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionActionInfo {
    pub(crate) title: String,
    pub(crate) badge_text: String,
    pub(crate) badge_background: Option<[u8; 4]>,
    pub(crate) badge_text_color: Option<[u8; 4]>,
    pub(crate) enabled: bool,
    pub(crate) opens_sidebar: bool,
    pub(crate) has_popup: bool,
    pub(crate) has_icon: bool,
    pub(crate) icon: Option<ExtensionIconData>,
}

impl ExtensionActionInfo {
    pub(crate) fn accessible_title(&self, fallback: &str) -> String {
        let title = self.title.trim();
        if title.is_empty() {
            fallback.to_string()
        } else {
            title.to_string()
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionInfo {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    /// Where its own pages are, while it runs.
    pub(crate) base_url: String,
    pub(crate) enabled: bool,
    pub(crate) loaded: bool,
    pub(crate) blocked: bool,
    pub(crate) load_error: Option<String>,
    pub(crate) pinned: bool,
    pub(crate) has_options: bool,
    pub(crate) options_url: Option<String>,
    pub(crate) icon: Option<ExtensionIconData>,
    pub(crate) has_sidebar: bool,
    pub(crate) opens_sidebar: bool,
    pub(crate) private_allowed: bool,
    pub(crate) private_refused: bool,
    pub(crate) is_update_pending: bool,
    pub(crate) removed: bool,
    pub(crate) can_review: bool,
    pub(crate) permissions: Vec<ExtensionPermissionGroup>,
    pub(crate) action: Option<ExtensionActionInfo>,
}

impl ExtensionInfo {
    pub(crate) fn status_label(&self) -> &'static str {
        if self.blocked {
            "Blocked"
        } else if !self.enabled {
            "Disabled"
        } else if self.loaded {
            "Loaded"
        } else {
            "Not loaded"
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionToolbarItem {
    pub(crate) extension_id: String,
    pub(crate) name: String,
    pub(crate) action: ExtensionActionInfo,
    pub(crate) pinned: bool,
}

impl ExtensionToolbarItem {
    pub(crate) fn title(&self) -> String {
        self.action.accessible_title(&self.name)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionShortcut {
    pub(crate) shortcut: String,
    pub(crate) extension_id: String,
    pub(crate) command: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionSidebarState {
    pub(crate) view_id: ViewId,
    pub(crate) owner_view_id: Option<ViewId>,
    pub(crate) extension_id: String,
    pub(crate) window_id: u64,
    pub(crate) tab_id: Option<u64>,
    pub(crate) visible: bool,
    pub(crate) presented: bool,
    pub(crate) follows_active_tab: bool,
    pub(crate) url: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ExtensionPopupState {
    pub(crate) view_id: ViewId,
    pub(crate) owner_view_id: Option<ViewId>,
    pub(crate) extension_id: String,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) shown: bool,
    pub(crate) title: String,
    pub(crate) url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionInstallPrompt {
    pub(crate) prompt_id: u64,
    pub(crate) is_update: bool,
    pub(crate) title: String,
    pub(crate) version_line: String,
    pub(crate) intro: String,
    pub(crate) groups: Vec<ExtensionPermissionGroup>,
    pub(crate) kept_intro: Option<String>,
    pub(crate) kept_groups: Vec<ExtensionPermissionGroup>,
    pub(crate) notice: String,
    pub(crate) is_signed: bool,
    pub(crate) is_reapproval: bool,
    pub(crate) replaces_folder_copy: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionPermissionPrompt {
    pub(crate) prompt_id: u64,
    pub(crate) title: String,
    pub(crate) intro: String,
    pub(crate) groups: Vec<ExtensionPermissionGroup>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ParsedExtensionsState {
    pub(crate) password_manager: Option<String>,
    pub(crate) passwords_taken: bool,
    pub(crate) allow_unsigned: bool,
    pub(crate) installed: Vec<ExtensionInfo>,
    pub(crate) toolbar: Vec<ExtensionToolbarItem>,
    pub(crate) shortcuts: Vec<ExtensionShortcut>,
    pub(crate) sidebars: Vec<ExtensionSidebarState>,
    pub(crate) sidebar: Option<ExtensionSidebarState>,
    pub(crate) popup: Option<ExtensionPopupState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExtensionWindowReportKey {
    view_ids: Vec<Option<u64>>,
    current_index: Option<u64>,
    focused: bool,
    is_private: bool,
    width: u32,
    height: u32,
    is_closing: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ExtensionAuxInput {
    pub(crate) buttons: MouseButtons,
    pub(crate) pointer: (f32, f32),
    pub(crate) pointer_cancelled: bool,
    pub(crate) press_view: Option<ViewId>,
    pub(crate) wheel_gesture_active: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionWindowMove {
    pub(crate) tab: Option<ViewId>,
    pub(crate) window: u64,
    pub(crate) index: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExtensionWindowRequestData {
    pub(crate) id: u64,
    pub(crate) kind: String,
    pub(crate) moves: Vec<ExtensionWindowMove>,
    pub(crate) tab: Option<ViewId>,
    pub(crate) window: u64,
    pub(crate) pinned: bool,
    pub(crate) urls: Vec<String>,
    pub(crate) focused: Option<bool>,
    pub(crate) state: Option<String>,
    pub(crate) popup: bool,
    pub(crate) private: bool,
    pub(crate) extension: String,
}

/// The window key of everything that no extension opened.
type OnceForView = Box<dyn FnOnce(&mut State, ViewId)>;

/// Extensions know the windows of Solene by the number of the window above
/// `EXTENSION_WINDOW_SHIFT` and this below it. The windows they open count on from here.
const MAIN_WINDOW: u64 = 1;

/// A window that an extension opened. Solene shows its pages as tabs, but the
/// extension closes, focuses and finds it as a window of its own.
#[derive(Debug, Clone, Default)]
pub(crate) struct ExtensionWindow {
    key: u64,
    is_popup: bool,
    tabs: Vec<TabId>,
    /// The tab to go back to once the window is gone.
    opener: Option<TabId>,
    /// The request that waits until the pages exist.
    waiting: Option<u64>,
    last_report: Option<ExtensionWindowReportKey>,
}

#[derive(Default)]
pub(crate) struct ExtensionsUi {
    pub(crate) windows: Vec<ExtensionWindow>,
    pub(crate) last_window_key: u64,
    /// Set once the extension subsystem has been started (real app setup or
    /// an ExtensionsChanged event). Tests that never start extensions keep
    /// seeing only the commands their feature expects.
    pub(crate) started: bool,
    /// The engine told once which extensions there are.
    pub(crate) known: bool,
    /// Turned Solene's own password saving off last, and whether that holds
    /// now: it doesn't while the extension is off.
    pub(crate) password_manager: Option<String>,
    pub(crate) passwords_taken: bool,
    pub(crate) allow_unsigned: bool,
    pub(crate) installed: Vec<ExtensionInfo>,
    pub(crate) toolbar: Vec<ExtensionToolbarItem>,
    pub(crate) shortcuts: Vec<ExtensionShortcut>,
    pub(crate) sidebars: Vec<ExtensionSidebarState>,
    pub(crate) sidebar: Option<ExtensionSidebarState>,
    pub(crate) popup: Option<ExtensionPopupState>,
    /// What the user asked for in a tab that has no page yet.
    waiting_for_view: Option<(TabId, OnceForView)>,
    /// The popup that closed last, and when.
    pub(crate) popup_closed: Option<(String, std::time::Instant)>,
    pub(crate) install_prompt: Option<ExtensionInstallPrompt>,
    pub(crate) permission_prompt: Option<ExtensionPermissionPrompt>,
    pub(crate) install_error: Option<String>,
    pub(crate) install_status: Option<String>,
    pub(crate) install_pending: bool,
    pub(crate) last_error: Option<String>,
    pub(crate) refresh_dirty: bool,
    pub(crate) list_request: Option<RequestId>,
    pub(crate) last_requested_view: Option<Option<ViewId>>,
    pub(crate) reserved_shortcuts_sig: Option<String>,
    pub(crate) last_window_report: Option<ExtensionWindowReportKey>,
    pub(crate) pending_moved_view: Option<ViewId>,
    pub(crate) closing_reported: bool,
    /// Snapshot scenes freeze sample state so mock-engine replies do not erase it.
    pub(crate) frozen_for_scene: bool,
    pub(crate) focused_aux_view: Option<ViewId>,
    pub(crate) focus_before_modal: Option<String>,
    pub(crate) aux_input: HashMap<ViewId, ExtensionAuxInput>,
    pub(crate) icon_cache: HashMap<(String, u64), rune::Pixels>,
}

impl ExtensionsUi {
    pub(crate) fn icon_pixels(&self, extension_id: &str) -> Option<&rune::Pixels> {
        if let Some(item) = self
            .toolbar
            .iter()
            .find(|item| item.extension_id == extension_id)
            && let Some(icon) = &item.action.icon
            && let Some(px) = self
                .icon_cache
                .get(&(extension_id.to_string(), icon.serial))
        {
            return Some(px);
        }
        if let Some(ext) = self.installed.iter().find(|ext| ext.id == extension_id)
            && let Some(icon) = ext
                .action
                .as_ref()
                .and_then(|action| action.icon.as_ref())
                .or(ext.icon.as_ref())
            && let Some(px) = self
                .icon_cache
                .get(&(extension_id.to_string(), icon.serial))
        {
            return Some(px);
        }
        None
    }
}

impl ExtensionsUi {
    pub(crate) fn is_aux_view(&self, view_id: ViewId) -> bool {
        if self
            .popup
            .as_ref()
            .is_some_and(|popup| popup.view_id == view_id)
        {
            return true;
        }
        if self
            .sidebar
            .as_ref()
            .is_some_and(|sidebar| sidebar.view_id == view_id)
        {
            return true;
        }
        self.sidebars
            .iter()
            .any(|sidebar| sidebar.view_id == view_id)
    }

    pub(crate) fn aux_view_ids(&self) -> Vec<ViewId> {
        let mut views = Vec::new();
        if let Some(popup) = &self.popup {
            views.push(popup.view_id);
        }
        if let Some(sidebar) = &self.sidebar
            && !views.contains(&sidebar.view_id)
        {
            views.push(sidebar.view_id);
        }
        for sidebar in &self.sidebars {
            if !views.contains(&sidebar.view_id) {
                views.push(sidebar.view_id);
            }
        }
        views
    }

    pub(crate) fn visible_sidebar(&self) -> Option<&ExtensionSidebarState> {
        self.sidebar
            .as_ref()
            .filter(|sidebar| sidebar.visible)
            .or_else(|| self.sidebars.iter().find(|sidebar| sidebar.visible))
    }

    pub(crate) fn popup_is_open(&self) -> bool {
        self.popup.as_ref().is_some_and(|popup| popup.shown)
    }

    pub(crate) fn aux_view_render_visible(&self, view_id: ViewId) -> bool {
        if self
            .popup
            .as_ref()
            .is_some_and(|popup| popup.view_id == view_id && popup.shown)
        {
            return true;
        }
        self.visible_sidebar()
            .is_some_and(|sidebar| sidebar.view_id == view_id)
    }

    pub(crate) fn aux_surface_view_for_key(&self, key: &str) -> Option<ViewId> {
        match key {
            EXTENSION_POPUP_SURFACE_KEY => self
                .popup
                .as_ref()
                .filter(|popup| popup.shown)
                .map(|popup| popup.view_id),
            EXTENSION_SIDEBAR_SURFACE_KEY => self.visible_sidebar().map(|sidebar| sidebar.view_id),
            _ => None,
        }
    }

    pub(crate) fn extension_name(&self, extension_id: &str) -> Option<&str> {
        self.installed
            .iter()
            .find(|extension| extension.id == extension_id)
            .map(|extension| extension.name.as_str())
    }

    pub(crate) fn aux_surface_key_for_view(&self, view_id: ViewId) -> Option<&'static str> {
        if self
            .popup
            .as_ref()
            .is_some_and(|popup| popup.view_id == view_id && popup.shown)
        {
            return Some(EXTENSION_POPUP_SURFACE_KEY);
        }
        if self
            .visible_sidebar()
            .is_some_and(|sidebar| sidebar.view_id == view_id)
        {
            return Some(EXTENSION_SIDEBAR_SURFACE_KEY);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// JSON parsing
// ---------------------------------------------------------------------------

fn value_str(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn value_bool(value: &Value, key: &str, default: bool) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn value_u64(value: &Value, key: &str) -> Option<u64> {
    value.get(key).and_then(|item| {
        item.as_u64()
            .or_else(|| item.as_i64().and_then(|number| u64::try_from(number).ok()))
    })
}

fn value_f64(value: &Value, key: &str) -> Option<f64> {
    value.get(key).and_then(Value::as_f64)
}

fn value_view_id(value: Option<&Value>) -> Option<ViewId> {
    let raw = value?.as_u64()?;
    (raw != 0).then(|| ViewId::new(raw))
}

fn value_color(value: &Value, key: &str) -> Option<[u8; 4]> {
    let items = value.get(key)?.as_array()?;
    if items.len() < 3 {
        return None;
    }
    let channel = |index: usize, default: u8| -> u8 {
        items
            .get(index)
            .and_then(Value::as_u64)
            .map(|value| value.min(255) as u8)
            .unwrap_or(default)
    };
    Some([channel(0, 0), channel(1, 0), channel(2, 0), channel(3, 255)])
}

fn parse_groups_value(value: Option<&Value>) -> Vec<ExtensionPermissionGroup> {
    let Some(array) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut groups = Vec::new();
    for item in array {
        if !item.is_object() {
            continue;
        }
        let heading = value_str(item, "heading").unwrap_or_default();
        let lines = item
            .get("lines")
            .and_then(Value::as_array)
            .map(|lines| {
                lines
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        groups.push(ExtensionPermissionGroup { heading, lines });
    }
    groups
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.as_chunks::<4>().0 {
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        } else if chunk[3] != b'=' {
            return None;
        }
    }
    Some(out)
}

fn parse_icon_data(value: &Value) -> Option<ExtensionIconData> {
    const MAX_ICON_DIM: u32 = 128;
    let serial = value.get("icon_serial").and_then(Value::as_u64)?;
    let width = u32::try_from(value.get("icon_width").and_then(Value::as_u64)?).ok()?;
    let height = u32::try_from(value.get("icon_height").and_then(Value::as_u64)?).ok()?;
    if serial == 0 || width == 0 || height == 0 || width > MAX_ICON_DIM || height > MAX_ICON_DIM {
        return None;
    }
    let b64 = value.get("icon_rgba_b64").and_then(Value::as_str)?;
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if b64.len() > expected.saturating_mul(2) + 16 {
        return None;
    }
    let rgba = decode_base64(b64)?;
    if rgba.len() != expected {
        return None;
    }
    Some(ExtensionIconData {
        serial,
        width,
        height,
        rgba,
    })
}

fn parse_action(value: &Value) -> ExtensionActionInfo {
    let icon = parse_icon_data(value);
    ExtensionActionInfo {
        title: value_str(value, "title").unwrap_or_default(),
        badge_text: value_str(value, "badge_text").unwrap_or_default(),
        badge_background: value_color(value, "badge_background_color"),
        badge_text_color: value_color(value, "badge_text_color"),
        enabled: value_bool(value, "enabled", true),
        opens_sidebar: value_bool(value, "opens_sidebar", false),
        has_popup: value_bool(value, "has_popup", false),
        has_icon: value_bool(value, "has_icon", false) || icon.is_some(),
        icon,
    }
}

fn parse_extension(item: &Value) -> ExtensionInfo {
    let load_error = item
        .get("load_error")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
        .map(str::to_string);
    let options_url = item
        .get("options_url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("moz-extension://") || url.starts_with("chrome-extension://"))
        .map(str::to_string);
    let action = item
        .get("action")
        .filter(|action| action.is_object())
        .map(parse_action);
    let icon = parse_icon_data(item);
    ExtensionInfo {
        id: value_str(item, "id").unwrap_or_default(),
        name: value_str(item, "name").unwrap_or_default(),
        version: value_str(item, "version").unwrap_or_default(),
        base_url: value_str(item, "base_url").unwrap_or_default(),
        enabled: value_bool(item, "enabled", true),
        loaded: value_bool(item, "loaded", false),
        blocked: value_bool(item, "blocked", false),
        load_error,
        pinned: value_bool(item, "pinned", false),
        has_options: value_bool(item, "has_options", false),
        options_url,
        icon,
        has_sidebar: value_bool(item, "has_sidebar", false),
        opens_sidebar: value_bool(item, "opens_sidebar", false),
        private_allowed: value_bool(item, "private_allowed", false),
        private_refused: value_bool(item, "private_refused", false),
        is_update_pending: value_bool(item, "is_update_pending", false),
        removed: value_bool(item, "removed", false),
        can_review: value_bool(item, "can_review", false),
        permissions: parse_groups_value(item.get("permissions")),
        action,
    }
}

fn parse_toolbar_item(item: &Value) -> ExtensionToolbarItem {
    ExtensionToolbarItem {
        extension_id: value_str(item, "extension_id").unwrap_or_default(),
        name: value_str(item, "name").unwrap_or_default(),
        action: parse_action(item),
        pinned: value_bool(item, "pinned", true),
    }
}

fn parse_sidebar(item: &Value) -> Option<ExtensionSidebarState> {
    let view_id = value_view_id(item.get("view_id"))?;
    let owner_view_id = value_view_id(item.get("owner_view_id"));
    Some(ExtensionSidebarState {
        view_id,
        owner_view_id,
        extension_id: value_str(item, "extension_id").unwrap_or_default(),
        window_id: value_u64(item, "window_id").unwrap_or(0),
        tab_id: item.get("tab_id").and_then(Value::as_u64),
        visible: value_bool(item, "visible", false),
        presented: value_bool(item, "presented", false),
        follows_active_tab: value_bool(item, "follows_active_tab", false),
        url: value_str(item, "url").unwrap_or_default(),
    })
}

fn parse_popup(item: &Value) -> Option<ExtensionPopupState> {
    let view_id = value_view_id(item.get("view_id"))?;
    let width = value_f64(item, "width").unwrap_or(0.0).clamp(0.0, 800.0) as f32;
    let height = value_f64(item, "height").unwrap_or(0.0).clamp(0.0, 600.0) as f32;
    Some(ExtensionPopupState {
        view_id,
        owner_view_id: value_view_id(item.get("owner_view_id")),
        extension_id: value_str(item, "extension_id").unwrap_or_default(),
        width,
        height,
        shown: value_bool(item, "shown", false),
        title: value_str(item, "title").unwrap_or_default(),
        url: value_str(item, "url").unwrap_or_default(),
    })
}

pub(crate) fn parse_extensions_state_json(json: &str) -> Option<ParsedExtensionsState> {
    let root: Value = serde_json::from_str(json).ok()?;
    if !root.is_object() {
        return None;
    }
    let allow_unsigned = value_bool(&root, "allow_unsigned", false);
    let installed = root
        .get("extensions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .map(parse_extension)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let toolbar = root
        .get("toolbar")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .map(parse_toolbar_item)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let shortcuts = root
        .get("shortcuts")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .filter_map(|item| {
                    let shortcut = value_str(item, "shortcut")?;
                    if shortcut.is_empty() {
                        return None;
                    }
                    Some(ExtensionShortcut {
                        shortcut,
                        extension_id: value_str(item, "extension_id").unwrap_or_default(),
                        command: value_str(item, "command").unwrap_or_default(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let sidebars = root
        .get("sidebars")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .filter_map(parse_sidebar)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let sidebar = root
        .get("sidebar")
        .filter(|item| item.is_object())
        .and_then(parse_sidebar)
        .filter(|sidebar| sidebar.visible)
        .or_else(|| sidebars.iter().find(|sidebar| sidebar.visible).cloned());
    let popup = root
        .get("popup")
        .filter(|item| item.is_object())
        .and_then(parse_popup);
    Some(ParsedExtensionsState {
        password_manager: value_str(&root, "password_manager"),
        passwords_taken: !value_bool(&root, "password_saving", true),
        allow_unsigned,
        installed,
        toolbar,
        shortcuts,
        sidebars,
        sidebar,
        popup,
    })
}

pub(crate) fn parse_extension_install_prompt(
    prompt_id: u64,
    json: &str,
) -> Option<ExtensionInstallPrompt> {
    let root: Value = serde_json::from_str(json).ok()?;
    if !root.is_object() {
        return None;
    }
    Some(ExtensionInstallPrompt {
        prompt_id,
        is_update: value_bool(&root, "is_update", false),
        title: value_str(&root, "title").unwrap_or_else(|| "Install extension".to_string()),
        version_line: value_str(&root, "version_line").unwrap_or_default(),
        intro: value_str(&root, "intro").unwrap_or_default(),
        groups: parse_groups_value(root.get("groups")),
        kept_intro: value_str(&root, "kept_intro").filter(|text| !text.is_empty()),
        kept_groups: parse_groups_value(root.get("kept_groups")),
        notice: value_str(&root, "notice").unwrap_or_default(),
        is_signed: value_bool(&root, "is_signed", false),
        is_reapproval: value_bool(&root, "is_reapproval", false),
        replaces_folder_copy: value_bool(&root, "replaces_folder_copy", false),
    })
}

pub(crate) fn parse_extension_permission_prompt(
    prompt_id: u64,
    json: &str,
) -> Option<ExtensionPermissionPrompt> {
    let root: Value = serde_json::from_str(json).ok()?;
    if !root.is_object() {
        return None;
    }
    Some(ExtensionPermissionPrompt {
        prompt_id,
        title: value_str(&root, "title").unwrap_or_else(|| "Extension permissions".to_string()),
        intro: value_str(&root, "intro").unwrap_or_default(),
        groups: parse_groups_value(root.get("groups")),
    })
}

fn parse_optional_view(value: &Value, key: &str) -> Option<ViewId> {
    value_view_id(value.get(key))
}

pub(crate) fn parse_extension_window_request(json: &str) -> Option<ExtensionWindowRequestData> {
    let root: Value = serde_json::from_str(json).ok()?;
    if !root.is_object() {
        return None;
    }
    let moves = root
        .get("moves")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .map(|item| ExtensionWindowMove {
                    tab: parse_optional_view(item, "tab"),
                    window: value_u64(item, "window").unwrap_or(1),
                    index: value_u64(item, "index").unwrap_or(0) as usize,
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let urls = root
        .get("urls")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Some(ExtensionWindowRequestData {
        id: value_u64(&root, "id").unwrap_or(0),
        kind: value_str(&root, "kind").unwrap_or_default(),
        moves,
        tab: parse_optional_view(&root, "tab"),
        window: value_u64(&root, "window").unwrap_or(0),
        pinned: value_bool(&root, "pinned", false),
        urls,
        focused: root.get("focused").and_then(Value::as_bool),
        state: value_str(&root, "state"),
        popup: value_bool(&root, "popup", false),
        private: value_bool(&root, "private", false),
        extension: value_str(&root, "extension").unwrap_or_default(),
    })
}

// ---------------------------------------------------------------------------
// Shortcut helpers
// ---------------------------------------------------------------------------

/// Canonical form used to compare browser/config chords with extension
/// shortcuts such as `Alt+Shift+U` or `Command+Shift+Y`.
pub(crate) fn normalize_shortcut(chord: &str) -> String {
    let trimmed = chord.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut parts = trimmed
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty());
    let mut modifiers: Vec<&'static str> = Vec::new();
    let mut pieces: Vec<&str> = parts.by_ref().collect();
    let key = if pieces.last().is_some_and(|part| {
        matches!(
            *part,
            "ctrl" | "control" | "cmd" | "command" | "alt" | "option" | "shift" | "super" | "meta"
        )
    }) {
        "+"
    } else {
        pieces.pop().unwrap_or("")
    };
    for part in pieces {
        let modifier = match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "command" | "mod" => "ctrl",
            "alt" | "option" => "alt",
            "shift" => "shift",
            "super" | "meta" | "logo" => "super",
            _ => continue,
        };
        if !modifiers.contains(&modifier) {
            modifiers.push(modifier);
        }
    }
    let order = ["ctrl", "alt", "shift", "super"];
    modifiers.sort_by_key(|modifier| order.iter().position(|item| item == modifier).unwrap_or(99));
    let key = match key.to_ascii_lowercase().as_str() {
        "escape" | "esc" => "escape".to_string(),
        "return" => "enter".to_string(),
        other => other.to_string(),
    };
    if modifiers.is_empty() {
        key
    } else {
        format!("{}+{}", modifiers.join("+"), key)
    }
}

pub(crate) fn reserved_browser_shortcuts(config: &Config) -> Vec<String> {
    let mut chords = Vec::new();
    let mut seen = BTreeSet::new();
    for chord in solene_core::keys::bindings(config).into_keys() {
        let normalized = normalize_shortcut(&chord);
        if !normalized.is_empty() && seen.insert(normalized) {
            chords.push(chord);
        }
    }
    chords
}

fn reserved_shortcuts_signature(chords: &[String]) -> String {
    chords.join("\u{1f}")
}

// ---------------------------------------------------------------------------
// State methods: startup, polling, state application
// ---------------------------------------------------------------------------

impl State {
    /// The extension that looks after the passwords instead of Solene.
    pub(crate) fn passwords_extension(&self) -> Option<&ExtensionInfo> {
        let ui = &self.extensions;
        let id = ui
            .password_manager
            .as_ref()
            .filter(|_| ui.passwords_taken)?;
        ui.installed.iter().find(|extension| extension.id == *id)
    }

    /// The name of the extension a page belongs to. Its address is only a
    /// number that says nothing.
    pub(crate) fn extension_of_page(&self, url: &str) -> Option<&str> {
        let base = |extension: &ExtensionInfo| !extension.base_url.is_empty();
        let mut all = self.extensions.installed.iter().filter(|one| base(one));
        all.find(|one| url.starts_with(&one.base_url))
            .map(|one| one.name.as_str())
    }

    /// Whether Solene may save or fill in passwords, as the setting says.
    pub(crate) fn handles_passwords(&self, setting: &str) -> bool {
        self.config.on(setting) && self.passwords_extension().is_none()
    }

    pub(crate) fn active_tab_view(&self) -> Option<ViewId> {
        self.browser.active_tab().and_then(|tab| tab.view)
    }

    /// Extensions work on a page. One of Solene's own, such as the start page,
    /// gets an empty one behind it first.
    fn with_extension_view(&mut self, run: impl FnOnce(&mut Self, ViewId) + 'static) {
        crate::parts::extras::end_quiet(self);
        if let Some(view_id) = self.active_tab_view() {
            run(self, view_id);
        } else if let Some(tab) = self.browser.active_tab_id() {
            self.extensions.waiting_for_view = Some((tab, Box::new(run)));
            self.create_blank_view(tab);
        }
    }

    /// Whether the view a tab gets is only there for an extension.
    pub(super) fn is_blank_view_for(&self, id: TabId) -> bool {
        let waiting = self.extensions.waiting_for_view.as_ref();
        let tab = self.browser.tab(id);
        waiting.is_some_and(|(wanted, _)| *wanted == id)
            && tab.is_some_and(|tab| !tab.trail.has_web())
    }

    /// Once the empty page is there: a page that starts to load closes the
    /// popup in front of it.
    pub(super) fn run_waiting_for_view(&mut self, tab: TabId, view_id: ViewId) {
        let waiting = &mut self.extensions.waiting_for_view;
        if let Some((_, run)) = waiting.take_if(|(wanted, _)| *wanted == tab) {
            run(self, view_id);
        }
    }

    /// The tab went elsewhere or got no page.
    pub(super) fn drop_waiting_for_view(&mut self, tab: TabId) {
        let waiting = &mut self.extensions.waiting_for_view;
        waiting.take_if(|(wanted, _)| *wanted == tab);
    }

    pub(crate) fn start_extensions(&mut self) {
        if self.extensions.started {
            return;
        }
        self.extensions.started = true;
        self.extensions.refresh_dirty = true;
        self.extensions.reserved_shortcuts_sig = None;
        self.sync_extension_shortcuts();
        // Initial list query passes None even if a view is already pending; the
        // poll hook follows up with the active view once it exists.
        self.send_extensions_list_request(None);
    }

    pub(crate) fn extensions_poll(&mut self) -> bool {
        if !self.extensions.started || self.extensions.frozen_for_scene {
            return false;
        }
        let mut changed = false;
        changed |= self.sync_extension_shortcuts();
        changed |= self.extensions_refresh_after_events();
        changed |= self.maybe_send_extension_window_report();
        changed |= self.sync_extension_aux_focus();
        changed
    }

    /// Request a coalesced extension list refresh without also emitting
    /// window reports or focus updates (used as a drain batch settles).
    pub(crate) fn extensions_refresh_after_events(&mut self) -> bool {
        if !self.extensions.started {
            return false;
        }
        let active_view = self.active_tab_view();
        let view_changed = self.extensions.last_requested_view != Some(active_view);
        if (self.extensions.refresh_dirty || view_changed) && self.extensions.list_request.is_none()
        {
            self.send_extensions_list_request(active_view);
            return true;
        }
        false
    }

    fn sync_extension_shortcuts(&mut self) -> bool {
        if !self.extensions.started {
            return false;
        }
        let chords = reserved_browser_shortcuts(&self.config);
        let signature = reserved_shortcuts_signature(&chords);
        if self.extensions.reserved_shortcuts_sig.as_deref() == Some(signature.as_str()) {
            return false;
        }
        let json = serde_json::to_string(&chords).unwrap_or_else(|_| "[]".to_string());
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionReserveShortcuts {
            request_id,
            shortcuts_json: json,
        });
        self.extensions.reserved_shortcuts_sig = Some(signature);
        true
    }

    fn send_extensions_list_request(&mut self, view_id: Option<ViewId>) -> RequestId {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionsList {
            request_id,
            view_id,
        });
        self.extensions.list_request = Some(request_id);
        self.extensions.last_requested_view = Some(view_id);
        self.extensions.refresh_dirty = false;
        request_id
    }

    pub(crate) fn refresh_extensions_now(&mut self) -> bool {
        self.extensions.refresh_dirty = true;
        if self.extensions.list_request.is_none() {
            let active_view = self.active_tab_view();
            self.send_extensions_list_request(active_view);
            return true;
        }
        false
    }

    pub(crate) fn on_extensions_changed(&mut self) -> bool {
        if !self.extensions.started {
            self.extensions.started = true;
            self.extensions.reserved_shortcuts_sig = None;
        }
        self.extensions.refresh_dirty = true;
        true
    }

    pub(crate) fn on_extensions_state(&mut self, request_id: RequestId, json: String) -> bool {
        if self.extensions.frozen_for_scene {
            return false;
        }
        let Some(parsed) = parse_extensions_state_json(&json) else {
            self.extensions.last_error = Some("Could not read extension state".to_string());
            return false;
        };
        self.extensions.last_error = None;
        let _ = request_id;
        self.extensions.list_request = None;
        self.apply_parsed_extensions_state(parsed)
    }

    /// Apply parsed extension state for scenes/tests without an events queue.
    pub(crate) fn apply_extensions_state_json(&mut self, json: &str) -> bool {
        let Some(parsed) = parse_extensions_state_json(json) else {
            return false;
        };
        self.apply_parsed_extensions_state(parsed)
    }

    fn apply_parsed_extensions_state(&mut self, parsed: ParsedExtensionsState) -> bool {
        let old_aux = self.extensions.aux_view_ids();
        let old_popup = self.extensions.popup.clone();
        let new_aux = {
            let mut views = Vec::new();
            if let Some(popup) = &parsed.popup {
                views.push(popup.view_id);
            }
            if let Some(sidebar) = &parsed.sidebar
                && !views.contains(&sidebar.view_id)
            {
                views.push(sidebar.view_id);
            }
            for sidebar in &parsed.sidebars {
                if !views.contains(&sidebar.view_id) {
                    views.push(sidebar.view_id);
                }
            }
            views
        };

        // Remove surfaces and tracking for auxiliary views that vanished or
        // changed kind; the bridge owns their lifetime and closes them itself.
        for old_id in &old_aux {
            if !new_aux.contains(old_id) {
                self.extensions.aux_input.remove(old_id);
                if self.extensions.focused_aux_view == Some(*old_id) {
                    self.extensions.focused_aux_view = None;
                }
                self.surfaces.remove(old_id);
                self.view_visible.remove(old_id);
                self.view_focus.remove(old_id);
                self.view_viewports.remove(old_id);
                self.view_cursors.remove(old_id);
                self.view_ime.remove(old_id);
                self.held_page_keys.retain(|key| key.view_id != *old_id);
            }
        }
        for new_id in &new_aux {
            self.ensure_extension_aux_tracking(*new_id);
        }

        let previous = std::mem::take(&mut self.extensions);
        let old_focused_aux = previous.focused_aux_view;
        let old_popup_shown_view = old_popup
            .as_ref()
            .filter(|popup| popup.shown)
            .map(|popup| popup.view_id);
        let new_popup_shown_view = parsed
            .popup
            .as_ref()
            .filter(|popup| popup.shown)
            .map(|popup| popup.view_id);

        let mut icon_cache = previous.icon_cache;
        let mut live_icon_keys: HashSet<(String, u64)> = HashSet::new();
        let mut cache_icon = |ext_id: &str, icon: &ExtensionIconData| {
            let key = (ext_id.to_string(), icon.serial);
            live_icon_keys.insert(key.clone());
            icon_cache.entry(key).or_insert_with(|| {
                rune::Pixels::from_rgba(icon.width, icon.height, icon.rgba.clone())
            });
        };
        for item in &parsed.toolbar {
            if let Some(icon) = &item.action.icon {
                cache_icon(&item.extension_id, icon);
            }
        }
        for ext in &parsed.installed {
            if let Some(icon) = ext.action.as_ref().and_then(|a| a.icon.as_ref()) {
                cache_icon(&ext.id, icon);
            }
            if let Some(icon) = &ext.icon {
                cache_icon(&ext.id, icon);
            }
        }
        icon_cache.retain(|key, _| live_icon_keys.contains(key));

        self.extensions = ExtensionsUi {
            windows: previous.windows,
            last_window_key: previous.last_window_key,
            started: previous.started,
            known: true,
            password_manager: parsed.password_manager,
            passwords_taken: parsed.passwords_taken,
            allow_unsigned: parsed.allow_unsigned,
            installed: parsed.installed,
            toolbar: parsed.toolbar,
            shortcuts: parsed.shortcuts,
            sidebars: parsed.sidebars,
            sidebar: parsed.sidebar,
            popup: parsed.popup,
            waiting_for_view: previous.waiting_for_view,
            popup_closed: previous.popup_closed,
            install_prompt: previous.install_prompt,
            permission_prompt: previous.permission_prompt,
            install_error: previous.install_error,
            install_status: previous.install_status,
            install_pending: previous.install_pending,
            last_error: previous.last_error,
            refresh_dirty: previous.refresh_dirty,
            list_request: previous.list_request,
            last_requested_view: previous.last_requested_view,
            reserved_shortcuts_sig: previous.reserved_shortcuts_sig,
            last_window_report: previous.last_window_report,
            pending_moved_view: previous.pending_moved_view,
            closing_reported: previous.closing_reported,
            frozen_for_scene: previous.frozen_for_scene,
            focused_aux_view: old_focused_aux.filter(|id| new_aux.contains(id)),
            focus_before_modal: previous.focus_before_modal,
            aux_input: previous.aux_input,
            icon_cache,
        };
        self.extensions
            .aux_input
            .retain(|view_id, _| new_aux.contains(view_id));

        // Drop frames/surfaces that belong neither to a tab nor to an aux view
        // named by the new state (for example a popup closed before its first
        // frame was processed).
        let tab_views: HashSet<ViewId> = self
            .browser
            .tabs
            .iter()
            .filter_map(|tab| tab.view)
            .collect();
        self.surfaces
            .retain(|view_id, _| tab_views.contains(view_id) || new_aux.contains(view_id));

        // Keep only aux tracking entries with the new state.
        for old_id in &old_aux {
            if !new_aux.contains(old_id) {
                self.view_visible.remove(old_id);
                self.view_focus.remove(old_id);
            }
        }

        // Popup shown transition false -> true (or a new popup view) focuses
        // the popup surface. Existing states without a popup never do this.
        if let Some(view_id) = new_popup_shown_view
            && old_popup_shown_view != Some(view_id)
        {
            self.pending_focus = Some(EXTENSION_POPUP_SURFACE_KEY.to_string());
            self.extensions.focused_aux_view = Some(view_id);
            if self.window_visible && self.window_focused {
                self.send_set_focus(view_id, true);
                self.view_focus.insert(view_id, true);
            }
        }

        // If the popup/sidebar that held focus vanished, return focus to the page.
        if let Some(focused) = old_focused_aux
            && !new_aux.contains(&focused)
            && self.focused_key.as_deref() == Some(EXTENSION_POPUP_SURFACE_KEY)
        {
            self.pending_focus = Some("page-surface".to_string());
        }

        self.sync_view_state();
        true
    }

    fn ensure_extension_aux_tracking(&mut self, view_id: ViewId) {
        self.view_visible.insert(view_id, true);
        self.view_focus.entry(view_id).or_insert(false);
        self.view_viewports.entry(view_id).or_insert_with(|| {
            ViewportSize::new(self.viewport.width.max(1), self.viewport.height.max(1), 1.0)
        });
        self.view_cursors.entry(view_id).or_default();
        self.view_ime.entry(view_id).or_default();
        let waker = self.render_waker.clone();
        if !self.surfaces.contains_key(&view_id) {
            let surface = self.surfaces.entry(view_id).or_default();
            if let Some(waker) = waker {
                surface.set_waker(waker);
            }
        }
    }

    /// Synchronise `SetFocus` for popup/sidebar views with whichever extension
    /// surface holds Rune keyboard focus.
    pub(crate) fn sync_extension_aux_focus(&mut self) -> bool {
        let aux_ids = self.extensions.aux_view_ids();
        if aux_ids.is_empty() {
            self.extensions.focused_aux_view = None;
            return false;
        }
        let target = self.extension_aux_focus_target();
        let mut changed = false;
        for view_id in &aux_ids {
            let rendered = self.extensions.aux_view_render_visible(*view_id);
            let want =
                target == Some(*view_id) && rendered && self.window_visible && self.window_focused;
            let had = self.view_focus.get(view_id).copied().unwrap_or(false);
            if had != want {
                self.send_set_focus(*view_id, want);
                self.view_focus.insert(*view_id, want);
                changed = true;
            }
        }
        let logical = target.filter(|view_id| {
            aux_ids.contains(view_id) && self.extensions.aux_view_render_visible(*view_id)
        });
        if self.extensions.focused_aux_view != logical {
            self.extensions.focused_aux_view = logical;
            changed = true;
        }
        changed
    }

    fn extension_aux_focus_target(&self) -> Option<ViewId> {
        if let Some(view_id) = self
            .focused_key
            .as_deref()
            .and_then(|key| self.extensions.aux_surface_view_for_key(key))
        {
            return Some(view_id);
        }
        if let Some(view_id) = self
            .pending_focus
            .as_deref()
            .and_then(|key| self.extensions.aux_surface_view_for_key(key))
        {
            return Some(view_id);
        }
        None
    }

    pub(crate) fn extension_aux_surface(&self, view_id: ViewId) -> Option<&NativeSurface> {
        self.surfaces.get(&view_id)
    }

    pub(crate) fn extension_aux_has_frame(&self, view_id: ViewId) -> bool {
        self.surfaces
            .get(&view_id)
            .and_then(|surface| surface.latest())
            .is_some()
    }

    pub(crate) fn resize_extension_sidebar_panel(
        &mut self,
        view_id: ViewId,
        rect: [f32; 4],
        scale: f32,
    ) {
        if !rect[2].is_finite() || !rect[3].is_finite() || rect[2] < 1.0 || rect[3] < 1.0 {
            return;
        }
        let width = rect[2].round().max(1.0) as u32;
        let height = rect[3].round().max(1.0) as u32;
        let scale = if scale.is_finite() {
            scale.clamp(1.0, 4.0)
        } else {
            1.0
        };
        let viewport = ViewportSize::new(width, height, scale);
        if self.view_viewports.get(&view_id) == Some(&viewport) {
            return;
        }
        self.push_resize_to_view(view_id, viewport);
    }

    // -----------------------------------------------------------------------
    // Manager page and install actions
    // -----------------------------------------------------------------------

    pub(crate) fn open_extensions_page(&mut self) {
        self.extensions.install_error = None;
        self.navigate_active(EXTENSIONS_URL);
        self.extensions.refresh_dirty = true;
        if self.extensions.started && self.extensions.list_request.is_none() {
            let active_view = self.active_tab_view();
            self.send_extensions_list_request(active_view);
        }
    }

    /// Ask the engine to install a file. It answers with a question.
    pub(crate) fn install_extension(&mut self, path: &std::path::Path) -> bool {
        self.extensions.install_status = None;
        let text = path.to_str().filter(|text| {
            path.is_absolute() && !text.contains('\0') && text.len() <= MAX_INSTALL_PATH_LEN
        });
        let Some(text) = text else {
            self.extensions.install_error =
                Some("Solene cannot open a file with this path.".to_string());
            return false;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.extensions.install_error = None;
        self.extensions.install_pending = true;
        self.extensions.install_status = Some(format!("Installing {name}…"));
        let path = text.to_string();
        self.request(
            |request_id| EngineCommand::ExtensionInstall {
                request_id,
                path,
                unattended: false,
            },
            |s, result| {
                if let Err(error) = result {
                    s.extensions.install_pending = false;
                    s.extensions.install_status = None;
                    s.extensions.install_error = Some(error.to_string());
                }
            },
        );
        true
    }

    pub(crate) fn extension_set_allow_unsigned(&mut self, enabled: bool) {
        self.extensions.allow_unsigned = enabled;
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionSetAllowUnsigned {
            request_id,
            enabled,
        });
    }

    pub(crate) fn extension_set_enabled(&mut self, extension_id: &str, enabled: bool) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionSetEnabled {
            request_id,
            extension_id: extension_id.to_string(),
            enabled,
        });
    }

    pub(crate) fn extension_remove(&mut self, extension_id: &str) {
        crate::parts::extras::forget_extension(self, extension_id);
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionRemove {
            request_id,
            extension_id: extension_id.to_string(),
        });
    }

    pub(crate) fn extension_set_private_allowed(&mut self, extension_id: &str, allowed: bool) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionSetPrivateAllowed {
            request_id,
            extension_id: extension_id.to_string(),
            allowed,
        });
    }

    pub(crate) fn extension_set_pinned(&mut self, extension_id: &str, pinned: bool) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionSetPinned {
            request_id,
            extension_id: extension_id.to_string(),
            pinned,
        });
    }

    pub(crate) fn extension_click_action(&mut self, extension_id: &str) {
        // The same click closed its popup, which is what it was for.
        if let Some((id, at)) = self.extensions.popup_closed.take()
            && id == extension_id
            && at.elapsed() < std::time::Duration::from_millis(400)
        {
            return;
        }
        let extension_id = extension_id.to_string();
        self.with_extension_view(move |s, view_id| {
            s.tell(|request_id| EngineCommand::ExtensionClickAction {
                request_id,
                view_id,
                extension_id,
            });
        });
    }

    pub(crate) fn extension_open_options(&mut self, extension_id: &str) {
        if let Some(options_url) = self
            .extensions
            .installed
            .iter()
            .find(|ext| ext.id == extension_id)
            .and_then(|ext| ext.options_url.clone())
        {
            let tab_id = self.browser.new_tab(TabState::NEW_TAB_URL, "Options");
            if self.private_window
                && let Some(tab) = self.browser.tab_mut(tab_id)
            {
                tab.private = true;
            }
            self.select_tab(tab_id);
            self.navigate_tab(tab_id, options_url);
            return;
        }
        let extension_id = extension_id.to_string();
        self.with_extension_view(move |s, view_id| {
            s.tell(|request_id| EngineCommand::ExtensionOpenOptions {
                request_id,
                view_id,
                extension_id,
            });
        });
    }

    pub(crate) fn extension_toggle_sidebar(&mut self, extension_id: &str) {
        let id = extension_id.to_string();
        self.with_extension_view(move |s, view_id| {
            s.tell(|request_id| EngineCommand::ExtensionToggleSidebar {
                request_id,
                view_id,
                extension_id: id,
            });
        });
        // Give immediate feedback; the refresh confirms the real state.
        if let Some(sidebar) = self.extensions.visible_sidebar()
            && sidebar.extension_id == extension_id
        {
            let sidebar_view = sidebar.view_id;
            for item in &mut self.extensions.sidebars {
                if item.view_id == sidebar_view {
                    item.visible = false;
                }
            }
            if self
                .extensions
                .sidebar
                .as_ref()
                .is_some_and(|item| item.view_id == sidebar_view)
            {
                self.extensions.sidebar = None;
            }
            self.release_extension_aux_input(sidebar_view);
            if self.extensions.focused_aux_view == Some(sidebar_view) {
                self.extensions.focused_aux_view = None;
            }
            self.sync_extension_aux_focus();
        }
    }

    pub(crate) fn close_extension_sidebar(&mut self) {
        if let Some(sidebar) = self.extensions.visible_sidebar() {
            let extension_id = sidebar.extension_id.clone();
            self.extension_toggle_sidebar(&extension_id);
        }
    }

    pub(crate) fn close_extension_popup(&mut self) -> bool {
        let Some(popup) = self
            .extensions
            .popup
            .as_ref()
            .filter(|popup| popup.shown)
            .cloned()
        else {
            return false;
        };
        let owner = popup
            .owner_view_id
            .or_else(|| self.active_tab_view())
            .unwrap_or(popup.view_id);
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionClosePopup {
            request_id,
            view_id: owner,
        });
        let now = std::time::Instant::now();
        self.extensions.popup_closed = Some((popup.extension_id.clone(), now));
        if let Some(state) = self.extensions.popup.as_mut() {
            state.shown = false;
        }
        self.release_extension_aux_input(popup.view_id);
        if self.extensions.focused_aux_view == Some(popup.view_id) {
            self.extensions.focused_aux_view = None;
        }
        if self.focused_key.as_deref() == Some(EXTENSION_POPUP_SURFACE_KEY)
            || self.pending_focus.as_deref() == Some(EXTENSION_POPUP_SURFACE_KEY)
        {
            self.pending_focus = Some("page-surface".to_string());
        }
        self.sync_extension_aux_focus();
        true
    }

    pub(crate) fn release_extension_aux_input(&mut self, view_id: ViewId) {
        self.extensions.aux_input.remove(&view_id);
        self.held_page_keys.retain(|key| key.view_id != view_id);
    }

    pub(crate) fn set_extension_notice(&mut self, title: &str, text: &str) {
        let words = match (title.trim(), text.trim()) {
            ("" | "Extensions", text) => text.to_string(),
            (title, "") => title.to_string(),
            (title, text) => format!("{title}: {text}"),
        };
        self.notify(Notice::new(words).icon(&crate::icons::PUZZLE));
    }

    pub(crate) fn dismiss_extension_overlay(&mut self) -> bool {
        if self.extensions.install_prompt.is_some() {
            return self.answer_extension_install(false);
        }
        if self.extensions.permission_prompt.is_some() {
            return self.answer_extension_permission(false);
        }
        self.close_extension_popup()
    }

    // -----------------------------------------------------------------------
    // Install / permission prompts
    // -----------------------------------------------------------------------

    fn focus_extension_modal(&mut self, key: &str) {
        if self.extensions.install_prompt.is_none() && self.extensions.permission_prompt.is_none() {
            let previous = self
                .focused_key
                .clone()
                .or_else(|| self.address_focused.then(|| "address-input".to_string()));
            self.extensions.focus_before_modal = previous;
        }
        self.pending_focus = Some(key.to_string());
    }

    fn restore_focus_after_extension_modal(&mut self) {
        if self.extensions.install_prompt.is_some() || self.extensions.permission_prompt.is_some() {
            let next = if self.extensions.permission_prompt.is_some() {
                "ext-perm-deny"
            } else {
                "ext-install-cancel"
            };
            self.pending_focus = Some(next.to_string());
            return;
        }
        let previous = self.extensions.focus_before_modal.take();
        let key = match previous {
            Some(key)
                if !key.is_empty()
                    && !key.starts_with("ext-")
                    && !key.starts_with("prompt-")
                    && !key.starts_with("dialog-") =>
            {
                key
            }
            _ => "page-surface".to_string(),
        };
        self.pending_focus = Some(key);
    }

    pub(crate) fn on_extension_install_prompt(&mut self, prompt_id: u64, json: String) -> bool {
        let Some(prompt) = parse_extension_install_prompt(prompt_id, &json) else {
            self.set_extension_notice("Extensions", "Could not read the install prompt.");
            return true;
        };
        self.extensions.install_prompt = Some(prompt);
        self.extensions.install_pending = false;
        self.extensions.install_status = None;
        self.focus_extension_modal("ext-install-cancel");
        true
    }

    pub(crate) fn on_extension_permission_prompt(&mut self, prompt_id: u64, json: String) -> bool {
        let Some(prompt) = parse_extension_permission_prompt(prompt_id, &json) else {
            self.set_extension_notice("Extensions", "Could not read the permission prompt.");
            return true;
        };
        self.extensions.permission_prompt = Some(prompt);
        self.focus_extension_modal("ext-perm-deny");
        true
    }

    pub(crate) fn on_extension_permission_closed(&mut self, prompt_id: u64) -> bool {
        let matches = self
            .extensions
            .permission_prompt
            .as_ref()
            .is_some_and(|prompt| prompt.prompt_id == prompt_id);
        if !matches {
            return false;
        }
        self.extensions.permission_prompt = None;
        self.restore_focus_after_extension_modal();
        true
    }

    pub(crate) fn answer_extension_install(&mut self, accept: bool) -> bool {
        let Some(prompt) = self.extensions.install_prompt.take() else {
            return false;
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerExtensionInstall {
            request_id,
            prompt_id: prompt.prompt_id,
            accept,
        });
        if !accept {
            self.extensions.install_status = None;
            crate::parts::extras::extension_declined(self);
        }
        self.restore_focus_after_extension_modal();
        true
    }

    pub(crate) fn answer_extension_permission(&mut self, accept: bool) -> bool {
        let Some(prompt) = self.extensions.permission_prompt.take() else {
            return false;
        };
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::AnswerExtensionPermission {
            request_id,
            prompt_id: prompt.prompt_id,
            accept,
        });
        self.restore_focus_after_extension_modal();
        true
    }

    pub(crate) fn on_extension_notice(&mut self, title: String, text: String) -> bool {
        self.extensions.install_pending = false;
        self.extensions.install_status = None;
        self.set_extension_notice(&title, &text);
        true
    }

    // -----------------------------------------------------------------------
    // Shortcut dispatch
    // -----------------------------------------------------------------------

    pub(crate) fn dispatch_extension_shortcut(&mut self, ev: &KeyEvent, _tx: &mut Tx) -> bool {
        if self.extensions.install_prompt.is_some()
            || self.extensions.permission_prompt.is_some()
            || self.current_prompt().is_some()
            || self.dialogs.current_dialog().is_some()
        {
            return false;
        }
        let Some(chord) = super::chord_of(ev) else {
            return false;
        };
        let normalized = normalize_shortcut(&chord);
        let Some(shortcut) = self
            .extensions
            .shortcuts
            .iter()
            .find(|entry| normalize_shortcut(&entry.shortcut) == normalized)
            .map(|entry| entry.shortcut.clone())
        else {
            return false;
        };
        self.with_extension_view(move |s, view_id| {
            s.tell(|request_id| EngineCommand::ExtensionDispatchShortcut {
                request_id,
                view_id,
                shortcut,
            });
        });
        true
    }

    // -----------------------------------------------------------------------
    // Window reports
    // -----------------------------------------------------------------------

    fn extension_window_of(&self, tab: TabId) -> Option<usize> {
        self.extensions
            .windows
            .iter()
            .position(|window| window.tabs.contains(&tab))
    }

    /// Forget tabs that are gone. A main window without tabs takes over the rest.
    fn prune_extension_windows(&mut self) {
        if self.extensions.windows.is_empty() {
            return;
        }
        let mut gone = Vec::new();
        let browser = &self.browser;
        self.extensions.windows.retain_mut(|window| {
            window.tabs.retain(|id| browser.tab(*id).is_some());
            if window.tabs.is_empty() {
                gone.push((window.key, window.waiting, window.last_report.take()));
            }
            !window.tabs.is_empty()
        });
        for (key, waiting, last_report) in gone {
            self.report_extension_window_closed(key, waiting, last_report);
        }
        let only_extension_tabs = self
            .browser
            .tabs
            .iter()
            .all(|tab| self.extension_window_of(tab.id).is_some());
        if only_extension_tabs {
            for window in std::mem::take(&mut self.extensions.windows) {
                self.report_extension_window_closed(window.key, window.waiting, window.last_report);
            }
        }
    }

    fn report_extension_window_closed(
        &mut self,
        key: u64,
        waiting: Option<u64>,
        last_report: Option<ExtensionWindowReportKey>,
    ) {
        if let Some(request) = waiting {
            self.reply_extension_window_request(request, "The window was closed", None);
        }
        if let Some(mut report) = last_report {
            report.is_closing = true;
            report.focused = false;
            report.view_ids.clear();
            report.current_index = None;
            self.send_extension_window_report_for(key, &report, None);
        }
    }

    fn extension_window_report_key(
        &self,
        window: Option<usize>,
        excluded_tab: Option<TabId>,
        is_closing: bool,
    ) -> ExtensionWindowReportKey {
        let included: Vec<(TabId, Option<ViewId>)> = self
            .browser
            .tabs
            .iter()
            .filter(|tab| {
                Some(tab.id) != excluded_tab && self.extension_window_of(tab.id) == window
            })
            .map(|tab| (tab.id, tab.view))
            .collect();
        let position = |id: TabId| included.iter().position(|(tab, _)| *tab == id);
        let active = self.browser.active_tab_id();
        // While another window has the focus, this one still shows a tab.
        let active_window = active.and_then(|id| self.extension_window_of(id));
        let shown = if active_window == window {
            active
        } else {
            active_window
                .and_then(|other| self.extensions.windows[other].opener)
                .or_else(|| included.first().map(|(tab, _)| *tab))
        };
        let current_index = shown.and_then(|id| {
            position(id).or_else(|| {
                if included.is_empty() {
                    return None;
                }
                // The shown tab closes: the one that takes its place.
                let before = self
                    .browser
                    .tabs
                    .iter()
                    .take_while(|tab| tab.id != id)
                    .filter(|tab| self.extension_window_of(tab.id) == window)
                    .count();
                Some(before.min(included.len() - 1))
            })
        });
        ExtensionWindowReportKey {
            view_ids: included
                .iter()
                .map(|(_, view)| view.map(ViewId::get))
                .collect(),
            current_index: current_index.map(|index| index as u64),
            focused: self.window_focused && active_window == window,
            is_private: self.private_window,
            width: self.viewport.width,
            height: self.viewport.height,
            is_closing,
        }
    }

    fn send_extension_window_report_for(
        &mut self,
        window_key: u64,
        key: &ExtensionWindowReportKey,
        moved_view_id: Option<ViewId>,
    ) {
        let is_popup = self
            .extensions
            .windows
            .iter()
            .any(|window| window.key == window_key && window.is_popup);
        let mut value = json!({
            "window_key": window_key,
            "is_popup": is_popup,
            "state": "normal",
            "focused": key.focused,
            "is_closing": key.is_closing,
            "bounds": {
                "x": 0,
                "y": 0,
                "width": key.width,
                "height": key.height,
            },
            "view_ids": key.view_ids,
            "current_index": key.current_index,
            "is_private": key.is_private,
        });
        if let Some(moved) = moved_view_id
            && let Some(object) = value.as_object_mut()
        {
            object.insert("moved_view_id".to_string(), json!(moved.get()));
        }
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionWindowReport {
            request_id,
            json: value.to_string(),
        });
    }

    fn main_window_key(&self) -> u64 {
        u64::from(self.window_id) << crate::shell::EXTENSION_WINDOW_SHIFT | MAIN_WINDOW
    }

    fn send_extension_window_reports(&mut self, force: bool, excluded_tab: Option<TabId>) -> bool {
        // Extensions only know windows with tabs.
        if !self.extensions.started || self.is_video_window() {
            return false;
        }
        self.prune_extension_windows();
        let moved = self.extensions.pending_moved_view.take();
        let mut sent = false;
        let key = self.extension_window_report_key(None, excluded_tab, false);
        if force || moved.is_some() || self.extensions.last_window_report.as_ref() != Some(&key) {
            self.send_extension_window_report_for(self.main_window_key(), &key, moved);
            self.extensions.last_window_report = Some(key);
            sent = true;
        }
        for index in 0..self.extensions.windows.len() {
            let key = self.extension_window_report_key(Some(index), excluded_tab, false);
            let window = &self.extensions.windows[index];
            let window_key = window.key;
            // The extension hears about its window once the pages in it exist.
            let is_ready = !window
                .tabs
                .iter()
                .any(|id| self.pending_creates.contains_key(id));
            if window.last_report.as_ref() != Some(&key) {
                self.send_extension_window_report_for(window_key, &key, None);
                sent = true;
            }
            let window = &mut self.extensions.windows[index];
            window.last_report = Some(key);
            if is_ready && let Some(request) = window.waiting.take() {
                self.reply_extension_window_request(request, "", Some(window_key));
            }
        }
        sent
    }

    pub(crate) fn maybe_send_extension_window_report(&mut self) -> bool {
        self.send_extension_window_reports(false, None)
    }

    pub(crate) fn force_extension_window_report(&mut self) -> bool {
        self.send_extension_window_reports(true, None)
    }

    pub(crate) fn send_extension_window_report_before_close_tab(&mut self, tab: TabId) -> bool {
        self.send_extension_window_reports(true, Some(tab))
    }

    pub(crate) fn send_closing_extension_window_report(&mut self) -> bool {
        if !self.extensions.started || self.extensions.closing_reported || self.is_video_window() {
            return false;
        }
        self.extensions.closing_reported = true;
        for window in std::mem::take(&mut self.extensions.windows) {
            self.report_extension_window_closed(window.key, window.waiting, window.last_report);
        }
        let key = self.extension_window_report_key(None, None, true);
        self.send_extension_window_report_for(self.main_window_key(), &key, None);
        self.extensions.last_window_report = Some(key);
        true
    }

    /// Close the tabs of a window that an extension opened, and go back to where it came from.
    fn close_extension_window(&mut self, index: usize) {
        let window = self.extensions.windows[index].clone();
        let was_active = self
            .browser
            .active_tab_id()
            .is_some_and(|id| window.tabs.contains(&id));
        if was_active
            && let Some(opener) = window.opener
            && self.browser.tab(opener).is_some()
        {
            self.select_tab(opener);
        }
        for tab in window.tabs {
            self.close_tab(tab);
        }
    }

    // -----------------------------------------------------------------------
    // Window requests
    // -----------------------------------------------------------------------

    fn reply_extension_window_request(
        &mut self,
        window_request_id: u64,
        error: &str,
        window_key: Option<u64>,
    ) {
        let request_id = self.next_request();
        self.send_untracked(EngineCommand::ExtensionWindowRequestDone {
            request_id,
            window_request_id,
            error: error.to_string(),
            window_key: window_key.unwrap_or(0),
            has_window_key: window_key.is_some(),
        });
    }

    pub(crate) fn on_extension_window_request(&mut self, request_id: u64, json: String) -> bool {
        if !self.extensions.started {
            self.extensions.started = true;
        }
        let Some(request) = parse_extension_window_request(&json) else {
            self.reply_extension_window_request(request_id, "Invalid window request", None);
            return false;
        };
        let window_request_id = if request.id != 0 {
            request.id
        } else {
            request_id
        };
        let mut changed = false;
        match request.kind.as_str() {
            "activate" => {
                if let Some(tab_id) = request.tab.and_then(|view_id| self.tab_for_view(view_id)) {
                    self.select_tab(tab_id);
                    changed = true;
                    self.reply_extension_window_request(window_request_id, "", None);
                } else {
                    self.reply_extension_window_request(window_request_id, "Unknown tab", None);
                }
            }
            "pin" => {
                if let Some(tab_id) = request.tab.and_then(|view_id| self.tab_for_view(view_id)) {
                    self.browser.set_pinned(tab_id, request.pinned);
                    self.force_extension_window_report();
                    changed = true;
                    self.reply_extension_window_request(window_request_id, "", None);
                } else {
                    self.reply_extension_window_request(window_request_id, "Unknown tab", None);
                }
            }
            "move" => {
                let mut moved = None;
                for step in &request.moves {
                    if step.window != 0 && step.window != self.main_window_key() {
                        continue;
                    }
                    let Some(view_id) = step.tab else { continue };
                    let Some(tab_id) = self.tab_for_view(view_id) else {
                        continue;
                    };
                    let Some(position) = self.browser.tabs.iter().position(|tab| tab.id == tab_id)
                    else {
                        continue;
                    };
                    // The main window takes it in.
                    if let Some(window) = self.extension_window_of(tab_id) {
                        self.extensions.windows[window]
                            .tabs
                            .retain(|id| *id != tab_id);
                    }
                    let tab = self.browser.tabs.remove(position);
                    let index = step.index.min(self.browser.tabs.len());
                    self.browser.tabs.insert(index, tab);
                    moved = Some(view_id);
                    changed = true;
                }
                if moved.is_none() {
                    moved = request.tab;
                }
                if changed {
                    self.extensions.pending_moved_view = moved;
                    self.sync_address_after_tab_switch();
                    self.sync_view_state();
                    self.force_extension_window_report();
                }
                self.reply_extension_window_request(window_request_id, "", None);
            }
            "create" => {
                if request.private && !self.private_window {
                    self.reply_extension_window_request(
                        window_request_id,
                        "Extensions cannot open a private window from this window",
                        None,
                    );
                    return false;
                }
                let urls = if request.urls.is_empty() {
                    vec![String::new()]
                } else {
                    request.urls.clone()
                };
                if urls.iter().any(|url| !is_extension_window_url_allowed(url)) {
                    self.reply_extension_window_request(
                        window_request_id,
                        "Extensions cannot open restricted URLs",
                        None,
                    );
                    return false;
                }
                let opener = self.browser.active_tab_id();
                let mut created = Vec::new();
                for url in urls {
                    let tab_id = self.browser.new_tab("", "New Tab");
                    if (request.private || self.private_window)
                        && let Some(tab) = self.browser.tab_mut(tab_id)
                    {
                        tab.private = true;
                    }
                    let trimmed = url.trim();
                    if !trimmed.is_empty() && !is_new_tab_url(trimmed) {
                        self.navigate_tab(tab_id, trimmed.to_string());
                    }
                    created.push(tab_id);
                }
                self.extensions.last_window_key =
                    self.extensions.last_window_key.max(self.main_window_key()) + 1;
                self.extensions.windows.push(ExtensionWindow {
                    key: self.extensions.last_window_key,
                    is_popup: request.popup,
                    tabs: created.clone(),
                    opener,
                    waiting: Some(window_request_id),
                    last_report: None,
                });
                // A new window has the focus unless the extension asks otherwise.
                if request.focused != Some(false)
                    && let Some(first) = created.first().copied()
                {
                    self.select_tab(first);
                } else {
                    self.sync_view_state();
                }
                self.maybe_send_extension_window_report();
                changed = true;
            }
            "update" => {
                // The tabs of the window share this one, so its size and state stay.
                if request.focused == Some(true) {
                    let active = self.browser.active_tab_id();
                    let index = self
                        .extensions
                        .windows
                        .iter()
                        .position(|window| window.key == request.window);
                    let target = match index {
                        Some(index) => self.extensions.windows[index].tabs.first().copied(),
                        None => active
                            .and_then(|id| self.extension_window_of(id))
                            .and_then(|other| self.extensions.windows[other].opener),
                    };
                    if let Some(tab) = target
                        && self.browser.tab(tab).is_some()
                        && active.and_then(|id| self.extension_window_of(id)) != index
                    {
                        self.select_tab(tab);
                        changed = true;
                    }
                }
                self.reply_extension_window_request(window_request_id, "", None);
            }
            "close" => {
                if let Some(index) = self
                    .extensions
                    .windows
                    .iter()
                    .position(|window| window.key == request.window)
                {
                    self.close_extension_window(index);
                    self.reply_extension_window_request(window_request_id, "", None);
                    changed = true;
                } else {
                    self.reply_extension_window_request(
                        window_request_id,
                        "An extension can only close the windows it opened",
                        None,
                    );
                }
            }
            _ => {
                self.reply_extension_window_request(
                    window_request_id,
                    "Unsupported window request",
                    None,
                );
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use solene_core::{FrameId, LoadState};
    use solene_engine::{
        CpuFrame, Engine, EngineCapabilities, EngineEvent, FrameData, PixelFormat, WakeCallback,
    };
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    type CommandLog = Arc<Mutex<Vec<EngineCommand>>>;
    type EventQueue = Arc<Mutex<VecDeque<EngineEvent>>>;

    struct FakeEngine {
        commands: CommandLog,
        events: EventQueue,
    }

    impl FakeEngine {
        fn new() -> (Self, CommandLog, EventQueue) {
            let commands: CommandLog = Arc::new(Mutex::new(Vec::new()));
            let events: EventQueue = Arc::new(Mutex::new(VecDeque::new()));
            (
                Self {
                    commands: Arc::clone(&commands),
                    events: Arc::clone(&events),
                },
                commands,
                events,
            )
        }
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

    fn fake_state() -> (State, CommandLog, EventQueue) {
        let (engine, commands, events) = FakeEngine::new();
        (State::for_test(Box::new(engine)), commands, events)
    }

    fn take_commands(commands: &CommandLog) -> Vec<EngineCommand> {
        std::mem::take(&mut *commands.lock().unwrap())
    }

    fn sample_aux_json(popup: bool, sidebar: bool) -> String {
        let sidebars = if sidebar {
            r#"[{"view_id":22,"owner_view_id":4,"extension_id":"ext@example","window_id":1,"tab_id":null,"visible":true,"presented":true,"follows_active_tab":false,"url":"moz-extension://ext/sidebar.html"}]"#
        } else {
            "[]"
        };
        let sidebar_root = if sidebar {
            r#"{"view_id":22,"owner_view_id":4,"extension_id":"ext@example","window_id":1,"tab_id":null,"visible":true,"presented":true,"follows_active_tab":false,"url":"moz-extension://ext/sidebar.html"}"#
        } else {
            "null"
        };
        let popup_root = if popup {
            r#"{"view_id":21,"owner_view_id":4,"extension_id":"ext@example","width":320,"height":220,"shown":true,"title":"Sample Extension","url":"moz-extension://ext/popup.html"}"#
        } else {
            "null"
        };
        format!(
            r#"{{
                "allow_unsigned": true,
                "active_view": 4,
                "extensions": [
                    {{
                        "id": "ext@example",
                        "name": "Sample Extension",
                        "version": "1.2.3",
                        "enabled": true,
                        "loaded": true,
                        "blocked": false,
                        "load_error": null,
                        "pinned": true,
                        "has_options": true,
                        "has_sidebar": true,
                        "opens_sidebar": false,
                        "private_allowed": false,
                        "private_refused": true,
                        "is_update_pending": false,
                        "permissions": [{{"heading": "Permissions", "lines": ["Read pages", "Block requests"]}}],
                        "action": {{
                            "title": "Sample",
                            "badge_text": "7",
                            "badge_background_color": [10, 20, 30, 255],
                            "badge_text_color": [240, 240, 240, 255],
                            "enabled": true,
                            "opens_sidebar": false,
                            "has_popup": true,
                            "has_icon": true
                        }}
                    }},
                    {{
                        "id": "blocked@example",
                        "name": "Blocked One",
                        "version": "0.1",
                        "enabled": false,
                        "loaded": false,
                        "blocked": true,
                        "load_error": "Manifest V3 service worker only",
                        "pinned": false,
                        "private_allowed": true,
                        "private_refused": false
                    }}
                ],
                "toolbar": [
                    {{
                        "extension_id": "ext@example",
                        "name": "Sample Extension",
                        "title": "Sample",
                        "badge_text": "7",
                        "badge_background_color": [10, 20, 30, 255],
                        "badge_text_color": [240, 240, 240, 255],
                        "enabled": true,
                        "opens_sidebar": false,
                        "has_popup": true,
                        "has_icon": true,
                        "pinned": true
                    }}
                ],
                "shortcuts": [{{"shortcut": "Alt+Shift+U", "extension_id": "ext@example", "command": "toggle"}}],
                "sidebars": {sidebars},
                "sidebar": {sidebar_root},
                "popup": {popup_root}
            }}"#
        )
    }

    #[test]
    fn state_json_parses_all_fields_and_tolerates_missing_ones() {
        let parsed = parse_extensions_state_json(&sample_aux_json(true, true)).expect("parse");
        assert!(parsed.allow_unsigned);
        assert_eq!(parsed.installed.len(), 2);
        assert_eq!(parsed.installed[0].id, "ext@example");
        assert_eq!(parsed.installed[0].name, "Sample Extension");
        assert_eq!(parsed.installed[0].version, "1.2.3");
        assert!(parsed.installed[0].loaded);
        assert!(parsed.installed[0].pinned);
        assert!(parsed.installed[0].has_options);
        assert!(parsed.installed[0].private_refused);
        assert_eq!(parsed.installed[0].permissions.len(), 1);
        assert_eq!(parsed.installed[0].permissions[0].lines.len(), 2);
        let action = parsed.installed[0].action.as_ref().expect("action");
        assert_eq!(action.badge_text, "7");
        assert_eq!(action.badge_background, Some([10, 20, 30, 255]));
        assert_eq!(action.badge_text_color, Some([240, 240, 240, 255]));
        assert!(parsed.installed[1].blocked);
        assert_eq!(
            parsed.installed[1].load_error.as_deref(),
            Some("Manifest V3 service worker only")
        );
        assert_eq!(parsed.toolbar.len(), 1);
        assert_eq!(parsed.toolbar[0].extension_id, "ext@example");
        assert_eq!(parsed.toolbar[0].action.badge_text, "7");
        assert!(parsed.toolbar[0].pinned);
        assert_eq!(parsed.shortcuts.len(), 1);
        assert_eq!(parsed.shortcuts[0].shortcut, "Alt+Shift+U");
        assert_eq!(parsed.sidebars.len(), 1);
        assert_eq!(parsed.sidebar.as_ref().unwrap().view_id, ViewId::new(22));
        let popup = parsed.popup.as_ref().expect("popup");
        assert_eq!(popup.view_id, ViewId::new(21));
        assert!(popup.shown);
        assert_eq!(popup.width, 320.0);
        assert_eq!(popup.height, 220.0);

        let empty = parse_extensions_state_json("{}").expect("empty object");
        assert!(!empty.allow_unsigned);
        assert!(empty.installed.is_empty());
        assert!(empty.toolbar.is_empty());
        assert!(empty.shortcuts.is_empty());
        assert!(empty.sidebar.is_none());
        assert!(empty.popup.is_none());
        assert!(parse_extensions_state_json("not json").is_none());
        assert!(parse_extensions_state_json("[]").is_none());
    }

    #[test]
    fn prompt_json_parses_groups_and_flags() {
        let install = parse_extension_install_prompt(
            9,
            r#"{
                "is_update": true,
                "title": "Example",
                "version_line": "1.0 → 1.1",
                "intro": "Intro",
                "groups": [{"heading": "New", "lines": ["Alpha", "Beta"]}],
                "kept_intro": "Kept",
                "kept_groups": [{"heading": "Old", "lines": ["Gamma"]}],
                "notice": "Unsigned",
                "is_signed": false,
                "is_reapproval": true,
                "replaces_folder_copy": true
            }"#,
        )
        .expect("install prompt");
        assert_eq!(install.prompt_id, 9);
        assert!(install.is_update);
        assert_eq!(install.title, "Example");
        assert_eq!(install.version_line, "1.0 → 1.1");
        assert_eq!(install.groups[0].heading, "New");
        assert_eq!(install.groups[0].lines, ["Alpha", "Beta"]);
        assert_eq!(install.kept_intro.as_deref(), Some("Kept"));
        assert_eq!(install.kept_groups[0].lines, ["Gamma"]);
        assert!(!install.is_signed);
        assert!(install.is_reapproval);
        assert!(install.replaces_folder_copy);
        assert!(parse_extension_install_prompt(1, "{}").is_some());

        let perm = parse_extension_permission_prompt(
            4,
            r#"{"title": "New permissions", "intro": "More", "groups": [{"heading": "Hosts", "lines": ["All sites"]}]}"#,
        )
        .expect("permission prompt");
        assert_eq!(perm.prompt_id, 4);
        assert_eq!(perm.title, "New permissions");
        assert_eq!(perm.groups[0].lines, ["All sites"]);
    }

    #[test]
    fn extension_json_parses_window_request_shapes() {
        let request = parse_extension_window_request(
            r#"{
                "id": 44,
                "kind": "move",
                "moves": [{"tab": 8, "window": 1, "index": 0}],
                "tab": 8,
                "window": 1,
                "pinned": true,
                "urls": ["https://example.com/"],
                "focused": true,
                "state": "maximized",
                "popup": false,
                "private": true,
                "extension": "Sample"
            }"#,
        )
        .expect("window request");
        assert_eq!(request.id, 44);
        assert_eq!(request.kind, "move");
        assert_eq!(request.moves.len(), 1);
        assert_eq!(request.moves[0].tab, Some(ViewId::new(8)));
        assert_eq!(request.moves[0].window, 1);
        assert_eq!(request.moves[0].index, 0);
        assert_eq!(request.tab, Some(ViewId::new(8)));
        assert_eq!(request.urls, ["https://example.com/"]);
        assert_eq!(request.focused, Some(true));
        assert!(request.private);
        assert!(request.pinned);
        assert!(parse_extension_window_request("null").is_none());
    }

    #[test]
    fn startup_reserves_shortcuts_and_coalesces_list_refresh() {
        let (mut state, commands, events) = fake_state();
        state.start_extensions();
        let sent = take_commands(&commands);
        let reserve = sent
            .iter()
            .find_map(|command| match command {
                EngineCommand::ExtensionReserveShortcuts { shortcuts_json, .. } => {
                    Some(shortcuts_json.clone())
                }
                _ => None,
            })
            .expect("reserve shortcuts command");
        let chords: Vec<String> = serde_json::from_str(&reserve).expect("reserve JSON");
        assert!(chords.iter().any(|chord| chord == "ctrl+t"));
        assert!(chords.iter().any(|chord| chord == "ctrl+l"));
        assert!(chords.iter().any(|chord| chord == "ctrl+s"));
        assert!(chords.iter().any(|chord| chord == "ctrl+shift+t"));
        assert!(chords.iter().any(|chord| chord == "f11"));
        let list_request = sent
            .iter()
            .find_map(|command| match command {
                EngineCommand::ExtensionsList {
                    request_id,
                    view_id,
                } => {
                    assert!(view_id.is_none(), "initial list request passes None");
                    Some(*request_id)
                }
                _ => None,
            })
            .expect("initial ExtensionsList");

        // An active view appearing while the first request is in flight does not
        // trigger a duplicate list request.
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(4)));
        state.sync_view_state();
        let _ = take_commands(&commands);
        state.handle_engine_event(EngineEvent::ExtensionsChanged { change: 0 });
        state.extensions_poll();
        assert!(
            !take_commands(&commands)
                .iter()
                .any(|command| matches!(command, EngineCommand::ExtensionsList { .. })),
            "request in flight coalesces refresh"
        );

        // The answer to request 1 clears it; the next poll asks once for the active view.
        state.handle_engine_event(EngineEvent::ExtensionsState {
            request_id: list_request,
            json: "{}".to_string(),
        });
        state.extensions_poll();
        let sent = take_commands(&commands);
        let second_request = sent
            .iter()
            .find_map(|command| match command {
                EngineCommand::ExtensionsList {
                    request_id,
                    view_id,
                } => {
                    assert_eq!(*view_id, Some(ViewId::new(4)));
                    Some(*request_id)
                }
                _ => None,
            })
            .expect("active-view ExtensionsList");

        // Several changes while request 2 is pending coalesce into one follow-up.
        state.handle_engine_event(EngineEvent::ExtensionsChanged { change: 1 });
        state.handle_engine_event(EngineEvent::ExtensionsChanged { change: 2 });
        state.extensions_poll();
        assert!(
            !take_commands(&commands)
                .iter()
                .any(|command| matches!(command, EngineCommand::ExtensionsList { .. }))
        );
        state.handle_engine_event(EngineEvent::ExtensionsState {
            request_id: second_request,
            json: "{}".to_string(),
        });
        state.extensions_poll();
        let sent = take_commands(&commands);
        let list_count = sent
            .iter()
            .filter(|command| matches!(command, EngineCommand::ExtensionsList { .. }))
            .count();
        assert_eq!(list_count, 1, "coalesced refresh sends one list request");

        // Config key changes resend the reserved browser chords with the poll hook.
        state
            .config
            .keys
            .insert("alt+t".to_string(), "tab.new".to_string());
        state.extensions_poll();
        let sent = take_commands(&commands);
        let reserve = sent
            .iter()
            .find_map(|command| match command {
                EngineCommand::ExtensionReserveShortcuts { shortcuts_json, .. } => {
                    Some(shortcuts_json.clone())
                }
                _ => None,
            })
            .expect("updated reserve shortcuts");
        let chords: Vec<String> = serde_json::from_str(&reserve).unwrap();
        assert!(chords.iter().any(|chord| chord == "alt+t"));
        let _ = events;
    }

    #[test]
    fn install_validates_paths_sends_command_and_answers_prompts() {
        let (mut state, commands, _events) = fake_state();
        state.open_extensions_page();
        assert_eq!(state.browser.active_tab().unwrap().url, EXTENSIONS_URL);
        let _ = take_commands(&commands);

        for wrong in ["", "relative/addon.xpi", "/tmp/nul\0.xpi"] {
            assert!(!state.install_extension(std::path::Path::new(wrong)));
            assert!(state.extensions.install_error.is_some(), "{wrong:?}");
        }
        assert!(take_commands(&commands).is_empty());
        assert!(state.install_extension(std::path::Path::new("/tmp/addon.xpi")));
        assert!(state.extensions.install_error.is_none());
        assert!(state.extensions.install_pending);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionInstall { path, .. } if path == "/tmp/addon.xpi"
        )));

        state.handle_engine_event(EngineEvent::ExtensionInstallPrompt {
            prompt_id: 70,
            json: r#"{"title":"Addon","is_signed":false,"groups":[]}"#.to_string(),
        });
        assert!(state.extensions.install_prompt.is_some());
        assert!(!state.extensions.install_pending);
        assert_eq!(state.pending_focus.as_deref(), Some("ext-install-cancel"));
        assert!(state.answer_extension_install(false));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerExtensionInstall {
                prompt_id: 70,
                accept: false,
                ..
            }
        )));
        assert!(state.extensions.install_prompt.is_none());

        state.handle_engine_event(EngineEvent::ExtensionPermissionPrompt {
            prompt_id: 71,
            json: r#"{"title":"Permission","groups":[]}"#.to_string(),
        });
        assert_eq!(state.pending_focus.as_deref(), Some("ext-perm-deny"));
        assert!(state.answer_extension_permission(true));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::AnswerExtensionPermission {
                prompt_id: 71,
                accept: true,
                ..
            }
        )));
        state.handle_engine_event(EngineEvent::ExtensionPermissionPrompt {
            prompt_id: 72,
            json: r#"{"title":"Permission","groups":[]}"#.to_string(),
        });
        assert!(!state.on_extension_permission_closed(71));
        assert!(state.extensions.permission_prompt.is_some());
        assert!(state.on_extension_permission_closed(72));
        assert!(state.extensions.permission_prompt.is_none());

        state.handle_engine_event(EngineEvent::ExtensionNotice {
            title: "Extensions".to_string(),
            text: "Something happened".to_string(),
        });
        assert_eq!(state.notices.last().unwrap().text, "Something happened");
    }

    #[test]
    fn manager_controls_map_to_engine_commands() {
        let (mut state, commands, _events) = fake_state();
        assert!(state.apply_extensions_state_json(&sample_aux_json(false, false)));
        state.extensions.started = false;
        let _ = take_commands(&commands);
        state.extension_set_enabled("ext@example", false);
        state.extension_set_pinned("ext@example", true);
        state.extension_remove("blocked@example");
        state.extension_set_private_allowed("ext@example", true);
        state.extension_set_allow_unsigned(true);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetEnabled { extension_id, enabled: false, .. }
                if extension_id == "ext@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetPinned { extension_id, pinned: true, .. }
                if extension_id == "ext@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionRemove { extension_id, .. }
                if extension_id == "blocked@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetPrivateAllowed { extension_id, allowed: true, .. }
                if extension_id == "ext@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionSetAllowUnsigned { enabled: true, .. }
        )));
        assert!(state.extensions.allow_unsigned);

        // Commands that need a view use the active tab's; without one they
        // wait for an empty page.
        state.extension_click_action("ext@example");
        assert!(matches!(
            take_commands(&commands).as_slice(),
            [EngineCommand::CreateView { options, .. }] if options.url == "about:blank"
        ));

        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(9)));
        state.extension_click_action("ext@example");
        state.extension_open_options("ext@example");
        state.extension_toggle_sidebar("ext@example");
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionClickAction { view_id, extension_id, .. }
                if *view_id == ViewId::new(9) && extension_id == "ext@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionOpenOptions { view_id, extension_id, .. }
                if *view_id == ViewId::new(9) && extension_id == "ext@example"
        )));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionToggleSidebar { view_id, extension_id, .. }
                if *view_id == ViewId::new(9) && extension_id == "ext@example"
        )));

        state.browser.set_view(tab, Some(ViewId::new(7)));
        state.extension_click_action("ext@example");
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionClickAction { view_id, .. } if *view_id == ViewId::new(7)
        )));

        // The start page has no view. It gets one, and then the click goes on
        // to that one and not to another tab.
        let second = state.browser.new_tab(TabState::NEW_TAB_URL, "New Tab");
        state.browser.select_tab(second);
        assert_eq!(state.active_tab_view(), None);
        state.extension_click_action("ext@example");
        let sent = take_commands(&commands);
        let [
            EngineCommand::CreateView {
                request_id,
                options,
            },
        ] = &sent[..]
        else {
            panic!("one view expected: {sent:?}");
        };
        assert_eq!(options.url, "about:blank");
        let view_id = ViewId::new(8);
        state.handle_engine_event(EngineEvent::Reply {
            request_id: *request_id,
            reply: Ok(EngineReply::ViewCreated { view_id }),
        });
        let url = "about:blank".to_string();
        state.handle_engine_event(EngineEvent::LoadStarted {
            view_id,
            url: url.clone(),
        });
        let clicked = |command: &EngineCommand| {
            matches!(command, EngineCommand::ExtensionClickAction { view_id, .. }
                if *view_id == ViewId::new(8))
        };
        assert!(!take_commands(&commands).iter().any(clicked), "too early");
        state.handle_engine_event(EngineEvent::LoadFinished { view_id, url });
        assert!(take_commands(&commands).iter().any(clicked));
        let tab = state.browser.active_tab().unwrap();
        assert!(tab.is_new_tab(), "{tab:?}");

        // The user goes elsewhere before that: the click is over.
        let third = state.browser.new_tab(TabState::NEW_TAB_URL, "New Tab");
        state.browser.select_tab(third);
        state.extension_click_action("ext@example");
        assert!(state.extensions.waiting_for_view.is_some());
        state.navigate_tab(third, "https://example.org/".into());
        assert!(state.extensions.waiting_for_view.is_none());
    }

    fn report_commands(commands: &[EngineCommand]) -> Vec<Value> {
        commands
            .iter()
            .filter_map(|command| match command {
                EngineCommand::ExtensionWindowReport { json, .. } => {
                    Some(serde_json::from_str(json).expect("report json"))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn window_reports_include_layout_and_close_reports_precede_close_view() {
        let (mut state, commands, _events) = fake_state();
        let t1 = state.browser.active_tab_id().unwrap();
        state.browser.set_view(t1, Some(ViewId::new(4)));
        let t2 = state.browser.new_tab("https://second.example/", "Second");
        if let Some(tab) = state.browser.tab_mut(t2) {
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(t2, Some(ViewId::new(8)));
        state.browser.select_tab(t1);
        state.viewport = ViewportSize::new(1000, 700, 1.0);
        state.sync_view_state();
        let _ = take_commands(&commands);

        state.start_extensions();
        let _ = take_commands(&commands);
        state.maybe_send_extension_window_report();
        let sent = take_commands(&commands);
        let reports = report_commands(&sent);
        let report = reports.last().expect("initial report");
        assert_eq!(report["window_key"], 1);
        assert_eq!(report["is_popup"], false);
        assert_eq!(report["state"], "normal");
        assert_eq!(report["focused"], true);
        assert_eq!(report["is_closing"], false);
        assert_eq!(report["view_ids"], serde_json::json!([4, 8]));
        assert_eq!(report["current_index"], 0);
        assert_eq!(report["is_private"], false);
        assert_eq!(report["bounds"]["width"], 1000);
        assert_eq!(report["bounds"]["height"], 700);

        // Switching tabs reports the new current index.
        state.select_tab(t2);
        let sent = take_commands(&commands);
        let reports = report_commands(&sent);
        let report = reports.last().expect("tab switch report");
        assert_eq!(report["view_ids"], serde_json::json!([4, 8]));
        assert_eq!(report["current_index"], 1);

        // Pinning forces a report even though the tab layout did not change.
        state.browser.set_pinned(t2, true);
        state.force_extension_window_report();
        let sent = take_commands(&commands);
        assert_eq!(report_commands(&sent).len(), 1);

        // Re-selecting a tab sends no report on every frame.
        state.maybe_send_extension_window_report();
        state.maybe_send_extension_window_report();
        assert!(report_commands(&take_commands(&commands)).is_empty());

        // Closing a tab reports the remaining layout before CloseView.
        state.select_tab(t1);
        let _ = take_commands(&commands);
        state.close_tab(t1);
        let sent = take_commands(&commands);
        let report_index = sent
            .iter()
            .position(|command| matches!(command, EngineCommand::ExtensionWindowReport { .. }))
            .expect("report before close");
        let close_index = sent
            .iter()
            .position(|command| matches!(command, EngineCommand::CloseView { .. }))
            .expect("close view");
        assert!(report_index < close_index, "report precedes CloseView");
        let reports = report_commands(&sent);
        let report = reports.last().expect("close report");
        assert_eq!(report["view_ids"], serde_json::json!([8]));
        assert_eq!(report["current_index"], 0);

        state.send_closing_extension_window_report();
        let sent = take_commands(&commands);
        let reports = report_commands(&sent);
        let report = reports.last().expect("closing report");
        assert_eq!(report["is_closing"], true);
        // Closing is reported only once.
        state.send_closing_extension_window_report();
        assert!(report_commands(&take_commands(&commands)).is_empty());
    }

    fn done_replies(commands: &[EngineCommand]) -> Vec<(u64, String, u64, bool)> {
        commands
            .iter()
            .filter_map(|command| match command {
                EngineCommand::ExtensionWindowRequestDone {
                    window_request_id,
                    error,
                    window_key,
                    has_window_key,
                    ..
                } => Some((
                    *window_request_id,
                    error.clone(),
                    *window_key,
                    *has_window_key,
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn window_requests_activate_pin_move_create_update_and_close() {
        let (mut state, commands, _events) = fake_state();
        let t1 = state.browser.active_tab_id().unwrap();
        state.browser.set_view(t1, Some(ViewId::new(4)));
        let t2 = state.browser.new_tab("https://second.example/", "Second");
        if let Some(tab) = state.browser.tab_mut(t2) {
            tab.navigation.load = LoadState::Loaded;
        }
        state.browser.set_view(t2, Some(ViewId::new(8)));
        state.browser.select_tab(t1);
        state.sync_view_state();
        state.start_extensions();
        let _ = take_commands(&commands);

        state.on_extension_window_request(
            101,
            r#"{"id":101,"kind":"activate","tab":8,"window":1}"#.to_string(),
        );
        assert_eq!(state.browser.active_tab_id(), Some(t2));
        let sent = take_commands(&commands);
        assert_eq!(done_replies(&sent), vec![(101, String::new(), 0, false)]);

        state.on_extension_window_request(
            102,
            r#"{"id":102,"kind":"pin","tab":4,"pinned":true,"window":1}"#.to_string(),
        );
        assert!(state.browser.tab(t1).unwrap().pinned);
        let sent = take_commands(&commands);
        assert_eq!(done_replies(&sent), vec![(102, String::new(), 0, false)]);
        assert!(
            sent.iter()
                .any(|command| matches!(command, EngineCommand::ExtensionWindowReport { .. }))
        );

        state.on_extension_window_request(
            103,
            r#"{"id":103,"kind":"move","window":1,"moves":[{"tab":8,"window":1,"index":0}]}"#
                .to_string(),
        );
        assert_eq!(state.browser.tabs[0].view, Some(ViewId::new(8)));
        assert_eq!(state.browser.tabs[1].view, Some(ViewId::new(4)));
        let sent = take_commands(&commands);
        let reports = report_commands(&sent);
        let report = reports.last().expect("move report");
        assert_eq!(report["view_ids"], serde_json::json!([8, 4]));
        assert_eq!(report["moved_view_id"], 8);
        assert_eq!(done_replies(&sent), vec![(103, String::new(), 0, false)]);

        // Create with a URL opens a focused tab. The answer names its own window
        // and waits until the page exists.
        state.on_extension_window_request(
            104,
            r#"{"id":104,"kind":"create","window":0,"urls":["https://created.example/"],"focused":true,"popup":false}"#
                .to_string(),
        );
        assert_eq!(
            state.browser.active_tab().unwrap().url,
            "https://created.example/"
        );
        assert!(state.browser.tabs.len() == 3);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::CreateView { options, .. }
                if options.url == "https://created.example/"
        )));
        assert_eq!(done_replies(&sent), vec![]);
        let popup = state.browser.active_tab_id().unwrap();
        state.browser.set_view(popup, Some(ViewId::new(40)));
        state.pending_creates.remove(&popup);
        state.maybe_send_extension_window_report();
        let sent = take_commands(&commands);
        assert_eq!(done_replies(&sent), vec![(104, String::new(), 2, true)]);
        let reports = report_commands(&sent);
        let own = reports.iter().find(|r| r["window_key"] == 2).unwrap();
        assert_eq!(own["view_ids"], json!([40]));
        assert_eq!(own["focused"], json!(state.window_focused));

        // Create with no URLs opens a background New Tab.
        let active_before = state.browser.active_tab_id();
        let tabs_before = state.browser.tabs.len();
        state.on_extension_window_request(
            105,
            r#"{"id":105,"kind":"create","window":0,"urls":[],"focused":false}"#.to_string(),
        );
        assert_eq!(state.browser.tabs.len(), tabs_before + 1);
        assert_eq!(state.browser.active_tab_id(), active_before);
        let sent = take_commands(&commands);
        assert_eq!(done_replies(&sent), vec![(105, String::new(), 3, true)]);

        state.on_extension_window_request(
            106,
            r#"{"id":106,"kind":"update","window":1,"focused":true,"state":"maximized"}"#
                .to_string(),
        );
        let sent = take_commands(&commands);
        assert_eq!(done_replies(&sent), vec![(106, String::new(), 0, false)]);

        let tabs_before_close = state.browser.tabs.len();
        state.on_extension_window_request(
            107,
            r#"{"id":107,"kind":"close","window":1}"#.to_string(),
        );
        let sent = take_commands(&commands);
        assert_eq!(
            done_replies(&sent),
            vec![(
                107,
                "An extension can only close the windows it opened".to_string(),
                0,
                false
            )]
        );
        assert_eq!(state.browser.tabs.len(), tabs_before_close);

        // Closing its own window closes the tab, goes back to where it was
        // opened from, and the browser hears that the window is gone.
        state.select_tab(popup);
        take_commands(&commands);
        state.on_extension_window_request(
            109,
            r#"{"id":109,"kind":"close","window":2}"#.to_string(),
        );
        let sent = take_commands(&commands);
        assert_eq!(done_replies(&sent), vec![(109, String::new(), 0, false)]);
        assert!(state.browser.tab(popup).is_none());
        assert_ne!(state.browser.active_tab_id(), Some(popup));
        assert!(
            report_commands(&sent)
                .iter()
                .any(|r| r["window_key"] == 2 && r["is_closing"] == true)
        );

        state.on_extension_window_request(108, "not json".to_string());
        let sent = take_commands(&commands);
        assert_eq!(done_replies(&sent).len(), 1);
        assert_eq!(done_replies(&sent)[0].0, 108);
    }

    #[test]
    fn shortcut_dispatch_normalizes_chords_and_browser_shortcuts_win() {
        assert_eq!(normalize_shortcut("Alt+Shift+U"), "alt+shift+u");
        assert_eq!(normalize_shortcut("alt + shift + u"), "alt+shift+u");
        assert_eq!(normalize_shortcut("Command+Shift+Y"), "ctrl+shift+y");
        assert_eq!(normalize_shortcut("shift+alt+u"), "alt+shift+u");

        let (mut state, commands, _events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(6)));
        assert!(state.apply_extensions_state_json(&sample_aux_json(false, false)));
        state.extensions.focus_before_modal = None;
        state.extensions.allow_unsigned = true;
        // Add a conflicting browser chord to verify browser shortcuts win.
        state.extensions.shortcuts.push(ExtensionShortcut {
            shortcut: "Ctrl+T".to_string(),
            extension_id: "ext@example".to_string(),
            command: "open".to_string(),
        });
        let _ = take_commands(&commands);

        let mut tx = Tx::default();
        let shortcut_event = KeyEvent {
            key: Key::Text("u".to_string()),
            mods: rune::Mods {
                alt: true,
                shift: true,
                ..rune::Mods::NONE
            },
        };
        assert!(super::super::on_app_key(
            &mut state,
            &shortcut_event,
            &mut tx
        ));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionDispatchShortcut {
                view_id,
                shortcut,
                ..
            } if *view_id == ViewId::new(6) && shortcut == "Alt+Shift+U"
        )));
        assert!(
            !sent
                .iter()
                .any(|command| matches!(command, EngineCommand::KeyInput { .. }))
        );

        // Ctrl+T is a browser shortcut, so it opens a tab instead of dispatching.
        let tabs_before = state.browser.tabs.len();
        let ctrl_t = KeyEvent {
            key: Key::Text("t".to_string()),
            mods: rune::Mods {
                cmd: true,
                ctrl: true,
                ..rune::Mods::NONE
            },
        };
        assert!(super::super::on_app_key(&mut state, &ctrl_t, &mut tx));
        assert_eq!(state.browser.tabs.len(), tabs_before + 1);
        let sent = take_commands(&commands);
        assert!(
            !sent
                .iter()
                .any(|command| matches!(command, EngineCommand::ExtensionDispatchShortcut { .. })),
            "browser shortcut must win over extension shortcut"
        );
    }

    #[test]
    fn popup_sidebar_views_track_surfaces_resize_and_cleanup_without_close_view() {
        let (mut state, commands, events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(4)));
        assert!(state.apply_extensions_state_json(&sample_aux_json(true, true)));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetFocus { view_id, focused: true, .. }
                if *view_id == ViewId::new(21)
        )));
        assert_eq!(
            state.pending_focus.as_deref(),
            Some(EXTENSION_POPUP_SURFACE_KEY)
        );
        assert!(state.surfaces.contains_key(&ViewId::new(21)));
        assert!(state.surfaces.contains_key(&ViewId::new(22)));
        assert_eq!(state.view_visible.get(&ViewId::new(21)), Some(&true));
        assert_eq!(state.view_visible.get(&ViewId::new(22)), Some(&true));
        assert!(state.view_viewports.contains_key(&ViewId::new(21)));
        assert!(state.view_cursors.contains_key(&ViewId::new(22)));
        assert!(state.extensions.popup_is_open());
        assert_eq!(
            state
                .extensions
                .visible_sidebar()
                .map(|sidebar| sidebar.view_id),
            Some(ViewId::new(22))
        );
        let _ = take_commands(&commands);

        // Frames for aux views render into their surfaces and release once.
        events.lock().unwrap().push_back(EngineEvent::FrameReady {
            view_id: ViewId::new(21),
            frame_id: FrameId::new(3),
            frame: FrameData::Cpu(CpuFrame {
                width: 1,
                height: 1,
                stride: 4,
                format: PixelFormat::Bgra8888Premultiplied,
                pixels: vec![1, 2, 3, 255],
            }),
        });
        assert!(state.drain_engine());
        let latest = state
            .surfaces
            .get(&ViewId::new(21))
            .and_then(|surface| surface.latest())
            .expect("popup frame rendered");
        assert_eq!(latest.id, 3);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
                if *view_id == ViewId::new(21) && *frame_id == FrameId::new(3)
        ));

        // Sidebar resize is debounced by the tracked viewport.
        state.resize_extension_sidebar_panel(ViewId::new(22), [0.0, 0.0, 360.0, 700.0], 1.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::Resize { view_id, viewport, .. }]
                if *view_id == ViewId::new(22) && *viewport == ViewportSize::new(360, 700, 1.0)
        ));
        state.resize_extension_sidebar_panel(ViewId::new(22), [0.0, 0.0, 360.0, 700.0], 1.0);
        assert!(take_commands(&commands).is_empty());
        state.resize_extension_sidebar_panel(ViewId::new(22), [0.0, 0.0, 340.0, 680.0], 1.0);
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::Resize { view_id, viewport, .. }]
                if *view_id == ViewId::new(22) && *viewport == ViewportSize::new(340, 680, 1.0)
        ));

        // A refreshed state without popup/sidebar removes tracking; no CloseView.
        assert!(state.apply_extensions_state_json("{}"));
        assert!(!state.surfaces.contains_key(&ViewId::new(21)));
        assert!(!state.surfaces.contains_key(&ViewId::new(22)));
        assert!(!state.view_visible.contains_key(&ViewId::new(21)));
        assert!(!state.view_focus.contains_key(&ViewId::new(22)));
        assert!(!state.view_viewports.contains_key(&ViewId::new(21)));
        let sent = take_commands(&commands);
        assert!(
            !sent
                .iter()
                .any(|command| matches!(command, EngineCommand::CloseView { .. })),
            "aux views are closed by the bridge, not by CloseView"
        );

        // Frames for a gone aux view are still dropped and released once.
        events.lock().unwrap().push_back(EngineEvent::FrameReady {
            view_id: ViewId::new(21),
            frame_id: FrameId::new(4),
            frame: FrameData::Cpu(CpuFrame {
                width: 1,
                height: 1,
                stride: 4,
                format: PixelFormat::Bgra8888Premultiplied,
                pixels: vec![1, 2, 3, 255],
            }),
        });
        assert!(!state.drain_engine());
        assert!(!state.surfaces.contains_key(&ViewId::new(21)));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::ReleaseFrame { view_id, frame_id, .. }]
                if *view_id == ViewId::new(21) && *frame_id == FrameId::new(4)
        ));
    }

    #[test]
    fn aux_input_forwarding_targets_the_auxiliary_view() {
        let (mut state, commands, _events) = fake_state();
        let tab = state.browser.active_tab_id().unwrap();
        state.browser.set_view(tab, Some(ViewId::new(4)));
        assert!(state.apply_extensions_state_json(&sample_aux_json(true, true)));
        let _ = take_commands(&commands);
        // Simulate a click-time focus transition even though opening the popup
        // already requested focus once.
        state.view_focus.insert(ViewId::new(21), false);
        state.extensions.focused_aux_view = None;

        state.on_aux_focus_change(ViewId::new(21), true);
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetFocus { view_id, focused: true, .. }
                if *view_id == ViewId::new(21)
        )));
        assert_eq!(
            state.focused_key.as_deref(),
            Some(EXTENSION_POPUP_SURFACE_KEY)
        );
        assert!(!state.page_focused());

        let mut tx = Tx::default();
        let wheel = WheelEvent::new(0.0, 120.0).at(25.0, 35.0);
        assert!(state.on_aux_wheel(ViewId::new(21), wheel, &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::MouseInput { view_id, event, .. }]
                if *view_id == ViewId::new(21) && event.event_type == MouseEventType::Wheel
                    && event.wheel_delta_y == -120.0
        ));

        let key_down = KeyEvent {
            key: Key::Text("a".to_string()),
            mods: rune::Mods::NONE,
        };
        assert!(state.on_aux_key_down(ViewId::new(21), &key_down, &mut tx));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::KeyInput { view_id, event, .. }
                if *view_id == ViewId::new(21)
                    && event.event_type == KeyEventType::Down
                    && event.code_point == u32::from('a')
        )));
        assert!(state.on_aux_key_up(ViewId::new(21), &key_down, &mut tx));
        let sent = take_commands(&commands);
        assert!(matches!(
            sent.as_slice(),
            [EngineCommand::KeyInput { view_id, event, .. }]
                if *view_id == ViewId::new(21) && event.event_type == KeyEventType::Up
        ));

        assert!(state.on_app_ime(&Ime::Commit("x".to_string()), &mut tx));
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::TextInput {
                view_id,
                event: TextInputEvent::Commit { text, .. },
                ..
            } if *view_id == ViewId::new(21) && text == "x"
        )));

        // Closing the popup sends ExtensionClosePopup and clears focus.
        let _ = take_commands(&commands);
        assert!(state.close_extension_popup());
        let sent = take_commands(&commands);
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::ExtensionClosePopup { view_id, .. }
                if *view_id == ViewId::new(4)
        )));
        assert!(!state.extensions.popup_is_open());
        assert_eq!(state.pending_focus.as_deref(), Some("page-surface"));
    }

    #[test]
    fn extension_icons_decode_and_cache_by_serial() {
        let (mut state, _commands, _events) = fake_state();
        // 1x1 red RGBA pixel: [255, 0, 0, 255] -> base64 "/wAA/w=="
        let json = serde_json::json!({
            "allow_unsigned": false,
            "extensions": [{
                "id": "icon@example",
                "name": "Icon Ext",
                "version": "1.0",
                "enabled": true,
                "loaded": true,
                "pinned": true,
                "has_options": true,
                "options_url": "moz-extension://11111111-1111-1111-1111-111111111111/options.html",
                "has_icon": true,
                "icon_serial": 9,
                "icon_width": 1,
                "icon_height": 1,
                "icon_rgba_b64": "/wAA/w=="
            }],
            "toolbar": [{
                "extension_id": "icon@example",
                "name": "Icon Ext",
                "title": "Icon Ext",
                "enabled": true,
                "pinned": true,
                "has_icon": true,
                "icon_serial": 9,
                "icon_width": 1,
                "icon_height": 1,
                "icon_rgba_b64": "/wAA/w=="
            }]
        })
        .to_string();
        assert!(state.apply_extensions_state_json(&json));
        assert!(state.extensions.icon_pixels("icon@example").is_some());
        assert!(state.extensions.icon_pixels("missing@example").is_none());

        // Clicking Options opens the extension's options_url directly even without an active web view.
        let before = state.browser.tabs.len();
        state.extension_open_options("icon@example");
        assert_eq!(state.browser.tabs.len(), before + 1);
        assert_eq!(
            state.browser.active_tab().map(|tab| tab.url.as_str()),
            Some("moz-extension://11111111-1111-1111-1111-111111111111/options.html")
        );
    }
}
