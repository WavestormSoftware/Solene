//! What fits on the toolbar. The address field shrinks first; after that the
//! least needed buttons move into the main menu.

use solene_core::AddressBarLayout;

use super::buttons;
use super::window_buttons::WindowButton;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::CONTROL;

pub(super) const GAP: f32 = 2.0;
/// Between the groups and the address field.
const SPACE: f32 = 8.0;
pub(super) const FIELD: f32 = 500.0;
/// The field while you type in it.
const FIELD_FOCUSED: f32 = 560.0;
/// Below this, buttons leave.
const FIELD_COMFORT: f32 = 200.0;
const FIELD_MIN: f32 = 96.0;
const PRIVATE_LABEL: f32 = 92.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Item {
    Button(String),
    /// An extension's button, by its place in the engine's list.
    Extension(usize),
    Private,
}

pub(super) struct Plan {
    pub left: Vec<Item>,
    pub right: Vec<Item>,
    pub hidden: Vec<Item>,
    /// The private label has room for its word.
    pub roomy: bool,
    /// Free space between the left group and the address field.
    pub before: f32,
    /// Room kept for the field, so that it widens in place.
    pub slot: f32,
    pub address: f32,
    pub pad_left: f32,
    pub pad_right: f32,
}

/// Leaves first when it gets tight. Back and the menu always stay.
const LEAVES_FIRST: &[&str] = &[
    "screenshot",
    "reader",
    "split",
    "palette",
    "home",
    "passwords",
    "history",
    "bookmarks",
    "newtab",
    "profile",
    "#extension",
    "downloads",
    "extensions",
    "forward",
    "sidebar",
    "reload",
];

fn rank(item: &Item) -> Option<usize> {
    let name = match item {
        Item::Button(name) => name.as_str(),
        Item::Extension(_) => "#extension",
        Item::Private => return None,
    };
    LEAVES_FIRST.iter().position(|other| *other == name)
}

fn width(items: &[Item], roomy: bool) -> f32 {
    items
        .iter()
        .map(|item| match item {
            Item::Private if roomy => PRIVATE_LABEL,
            _ => CONTROL,
        } + GAP)
        .sum()
}

pub(super) struct Frame {
    pub width: f32,
    pub inset_left: f32,
    pub inset_right: f32,
    pub buttons_left: usize,
    pub buttons_right: usize,
}

impl Frame {
    pub(super) fn new(
        width: f32,
        insets: rune::ChromeInsets,
        (left, right): &(Vec<WindowButton>, Vec<WindowButton>),
    ) -> Self {
        Self {
            width,
            inset_left: insets.leading,
            inset_right: insets.trailing,
            buttons_left: left.len(),
            buttons_right: right.len(),
        }
    }
}

pub(super) fn plan(s: &State, t: &ThemeTokens, frame: &Frame) -> Plan {
    let known = |names: &[String]| -> Vec<Item> {
        names
            .iter()
            .filter(|name| buttons::is_available(s, t, name))
            .map(|name| Item::Button(name.clone()))
            .collect()
    };
    let mut left = known(&s.config.toolbar.left);
    let mut right = Vec::new();
    if s.private_window {
        right.push(Item::Private);
    }
    right.extend((0..s.extensions.toolbar.len()).map(Item::Extension));
    right.extend(known(&s.config.toolbar.right));

    let pad = 7.0;
    let pad_left = frame.inset_left.max(pad);
    let pad_right = frame.inset_right.max(pad);
    let roomy = frame.width >= 900.0;
    let controls = |count: usize| {
        if count == 0 {
            0.0
        } else {
            count as f32 * (CONTROL + GAP) + SPACE
        }
    };
    let edge_left = pad_left + controls(frame.buttons_left);
    let edge_right = pad_right + controls(frame.buttons_right);
    let room = |left: &[Item], right: &[Item]| {
        frame.width
            - edge_left
            - edge_right
            - width(left, roomy)
            - width(right, roomy)
            - 2.0 * SPACE
    };

    let mut hidden = Vec::new();
    while room(&left, &right) < FIELD_COMFORT {
        let candidates = left.iter().chain(right.iter());
        // Of several with the same rank the last one goes.
        let Some(gone) = candidates
            .filter(|item| rank(item).is_some())
            .min_by_key(|item| {
                let place = match item {
                    Item::Extension(index) => usize::MAX - index,
                    _ => 0,
                };
                (rank(item), place)
            })
            .cloned()
        else {
            break;
        };
        left.retain(|item| *item != gone);
        right.retain(|item| *item != gone);
        hidden.push(gone);
        // What leaves must be reachable, also when nobody asked for a menu.
        let menu = Item::Button("menu".to_string());
        if !left.contains(&menu) && !right.contains(&menu) {
            right.push(menu);
        }
    }

    let room = room(&left, &right).max(FIELD_MIN);
    let (slot, address) = match s.config.toolbar.address_bar {
        AddressBarLayout::Fill => (room, room),
        AddressBarLayout::Centered if s.parts.toolbar.wide => {
            (room.min(FIELD_FOCUSED), room.min(FIELD_FOCUSED))
        }
        AddressBarLayout::Centered => (room.min(FIELD_FOCUSED), room.min(FIELD)),
    };
    let (slot, address) = (slot.floor(), address.floor());
    // Centered in the window, unless a group is in the way.
    let start = edge_left + width(&left, roomy) + SPACE;
    let end = start + room - slot;
    let at = ((frame.width - slot) / 2.0).clamp(start, end.max(start));
    Plan {
        before: (at - start + SPACE).round(),
        left,
        right,
        hidden,
        roomy,
        slot,
        address,
        pad_left,
        pad_right,
    }
}
