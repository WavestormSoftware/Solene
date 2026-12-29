//! Groups: a name, a colour, and the tabs that carry its id.

use rune::Color;
use solene_core::TabId;
use solene_store::TabGroup;

use super::layout::GroupShape;
use super::order;
use crate::state::State;
use crate::theme::ThemeTokens;

/// Stored name, label and hue. The first is without colour.
pub(super) const COLOURS: [(&str, &str, f32); 7] = [
    ("grey", "Grey", 0.0),
    ("blue", "Blue", 250.0),
    ("teal", "Teal", 195.0),
    ("green", "Green", 150.0),
    ("yellow", "Yellow", 85.0),
    ("orange", "Orange", 45.0),
    ("purple", "Purple", 305.0),
];

pub(super) fn colour(t: &ThemeTokens, name: &str) -> Color {
    let hue = COLOURS.iter().find(|(id, ..)| *id == name).map(|c| c.2);
    let (light, chroma) = if t.dark { (0.76, 0.10) } else { (0.60, 0.12) };
    match hue {
        Some(hue) if hue > 0.0 => rune::oklch(light, chroma, hue),
        _ => rune::oklch(light, 0.0, 0.0),
    }
}

pub(super) fn name(group: &TabGroup) -> String {
    if group.name.trim().is_empty() {
        "Unnamed group".to_string()
    } else {
        group.name.clone()
    }
}

impl State {
    /// The groups that have tabs in this window, in their order.
    pub(super) fn groups_here(&self) -> Vec<TabGroup> {
        let mut seen: Vec<i64> = Vec::new();
        for id in self.browser.tabs.iter().filter_map(|tab| tab.group) {
            if !seen.contains(&id) {
                seen.push(id);
            }
        }
        seen.into_iter()
            .map(|id| {
                self.store.groups().get(id).unwrap_or(TabGroup {
                    id,
                    name: String::new(),
                    colour: "grey".to_string(),
                    collapsed: false,
                })
            })
            .collect()
    }

    pub(super) fn group_shapes(&self) -> Vec<GroupShape> {
        self.groups_here()
            .into_iter()
            .map(|group| GroupShape {
                id: group.id,
                collapsed: group.collapsed,
                chip: (name(&group).chars().count() as f32 * 7.2 + 34.0).clamp(48.0, 150.0),
            })
            .collect()
    }

    pub(super) fn change_group(&mut self, id: i64, change: impl FnOnce(&mut TabGroup)) {
        if let Some(mut group) = self.groups_here().into_iter().find(|group| group.id == id) {
            change(&mut group);
            self.store.groups().put(group);
        }
    }

    pub(super) fn toggle_group(&mut self, id: i64) {
        self.change_group(id, |group| group.collapsed = !group.collapsed);
    }

    pub(super) fn group_tabs(&self, id: i64) -> Vec<TabId> {
        order::members(&self.browser.tabs, id)
    }
}
