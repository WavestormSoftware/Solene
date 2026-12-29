//! The entries that extensions add to a context menu.

use std::collections::HashSet;

use serde_json::Value;
use solene_core::ViewId;
use solene_engine::EngineCommand;

use super::menu::close;
use crate::icons;
use crate::state::State;
use crate::ui::{Item, Menu};

/// An extension must not be able to fill the memory or the screen.
const MAX_MENUS: usize = 32;
const MAX_ITEMS: usize = 200;

struct Entry {
    id: u64,
    parent: Option<u64>,
    kind: String,
    title: String,
    enabled: bool,
    checked: bool,
}

struct Group {
    extension: String,
    entries: Vec<Entry>,
}

fn text(value: &Value, key: &str) -> String {
    let text = value.get(key).and_then(Value::as_str).unwrap_or("");
    text.trim().to_string()
}

fn flag(value: &Value, key: &str, default: bool) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn parse(json: &str) -> Vec<Group> {
    let Ok(Value::Array(menus)) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let mut left = MAX_ITEMS;
    let mut groups = Vec::new();
    for menu in menus.iter().take(MAX_MENUS) {
        let Some(items) = menu.get("items").and_then(Value::as_array) else {
            continue;
        };
        let entries: Vec<_> = items
            .iter()
            .filter_map(|item| {
                let id = item.get("id")?.as_u64().filter(|id| *id != 0)?;
                Some(Entry {
                    id,
                    parent: item.get("parent_id").and_then(Value::as_u64),
                    kind: text(item, "type"),
                    title: text(item, "title"),
                    enabled: flag(item, "enabled", true),
                    checked: flag(item, "checked", false),
                })
            })
            .take(left)
            .collect();
        left -= entries.len();
        if !entries.is_empty() {
            groups.push(Group {
                extension: text(menu, "extension_name"),
                entries,
            });
        }
    }
    groups
}

/// More than this many entries of one extension get a menu of their own.
const INLINE: usize = 2;

/// Drops the one entry that only holds the others: the menu has the name of
/// the extension already.
fn flatten(group: &mut Group) {
    let mut roots = group.entries.iter().filter(|entry| entry.parent.is_none());
    if let (Some(root), None) = (roots.next().map(|root| root.id), roots.next())
        && group.entries.len() > 1
    {
        group.entries.retain(|entry| entry.id != root);
        for entry in &mut group.entries {
            entry.parent = entry.parent.filter(|parent| *parent != root);
        }
    }
}

/// The menu of the extension the user opened, if there is one.
pub(super) fn opened<'t>(
    menu: Menu<'t>,
    json: &str,
    view_id: ViewId,
    open: usize,
) -> Result<Menu<'t>, Menu<'t>> {
    let Some(mut group) = parse(json).into_iter().nth(open) else {
        return Err(menu);
    };
    flatten(&mut group);
    let name = if group.extension.is_empty() {
        "Back".to_string()
    } else {
        group.extension.clone()
    };
    let back = Item::new("ctx-ext-back", name).icon(&icons::ARROW_LEFT);
    let menu = menu.item(back, move |s: &mut State, tx| {
        s.parts.tools.menu_group = None;
        tx.focus(format!("ctx-ext-group-{open}"), false);
    });
    Ok(entries(menu.line(), &group, view_id))
}

/// Append the entries of every extension, each behind a line.
pub(super) fn append<'t>(mut menu: Menu<'t>, json: &str, view_id: ViewId) -> Menu<'t> {
    let mut lined = false;
    for (at, group) in parse(json).iter().enumerate() {
        let all = group.entries.iter();
        if all.filter(|entry| entry.kind != "separator").count() <= INLINE {
            menu = entries(menu.line(), group, view_id);
            lined = false;
            continue;
        }
        if !lined {
            menu = menu.line();
            lined = true;
        }
        let name = match group.extension.as_str() {
            "" => "Extension",
            name => name,
        };
        let item = Item::new(format!("ctx-ext-group-{at}"), name)
            .icon(&icons::PUZZLE)
            .note("…");
        menu = menu.item(item, move |s: &mut State, tx| {
            s.parts.tools.menu_group = Some(at);
            tx.focus("ctx-ext-back", false);
        });
    }
    menu
}

fn entries<'t>(mut menu: Menu<'t>, group: &Group, view_id: ViewId) -> Menu<'t> {
    let parents: HashSet<u64> = group.entries.iter().filter_map(|e| e.parent).collect();
    let alone = group.entries.len() == 1;
    for entry in &group.entries {
        if entry.kind == "separator" {
            menu = menu.line();
            continue;
        }
        let mut name = match (entry.title.as_str(), group.extension.as_str()) {
            ("", "") => "Extension action".to_string(),
            ("", extension) => extension.to_string(),
            (title, extension) if alone && !extension.is_empty() && !title.contains(extension) => {
                format!("{extension}: {title}")
            }
            (title, _) => title.to_string(),
        };
        if entry.parent.is_some() {
            name = format!("  {name}");
        }
        let id = entry.id;
        let ticks = matches!(entry.kind.as_str(), "checkbox" | "radio");
        // The parent of a submenu is its title: the entries follow it.
        let enabled = entry.enabled && !parents.contains(&id);
        let mut item = Item::new(format!("ctx-ext-{id}"), name)
            .icon(if ticks && entry.checked {
                &icons::CHECK
            } else {
                &icons::PUZZLE
            })
            .enabled(enabled);
        if ticks {
            item = item.ticked(entry.checked);
        }
        menu = menu.item(item, move |s: &mut State, tx| {
            close(s, tx);
            s.tell(|request_id| EngineCommand::ExtensionContextMenuClick {
                request_id,
                view_id,
                item_id: id,
                modifiers: 0,
            });
        });
    }
    menu
}
