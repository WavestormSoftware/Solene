//! Where every tab is drawn, and which place a point stands for. Drawing and
//! dragging use the same numbers, so they can't disagree.

use solene_core::{TabId, TabState};

use super::order::Slot;

pub(super) const GAP: f32 = 2.0;
const PIN_GAP: f32 = 4.0;
const PIN_COLUMNS: usize = 4;
const PIN_HEIGHT: f32 = 36.0;
const AREA_GAP: f32 = 10.0;
const INDENT: f32 = 10.0;
const TAB_MIN: f32 = 76.0;
const TAB_MAX: f32 = 220.0;
/// Pinned tabs on top, and everything in the collapsed sidebar.
pub(super) const CELL: f32 = 32.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Form {
    /// The sidebar with titles.
    Rows,
    /// The collapsed sidebar.
    Rail,
    /// Tabs on top.
    Top,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Frame {
    pub(super) form: Form,
    /// Room across for the sidebar, along for tabs on top.
    pub(super) width: f32,
    pub(super) row: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Item {
    Tab(TabId),
    Header(i64),
    /// The coloured line that holds a group together.
    Line(i64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Place {
    pub(super) item: Item,
    pub(super) rect: [f32; 4],
    pub(super) group: Option<i64>,
    /// Index of the tab, or of the first tab of the group, without the moving ones.
    index: usize,
    /// Tabs this stands for: a collapsed group is one item with all of its tabs.
    count: usize,
}

/// A group as far as the layout cares.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct GroupShape {
    pub(super) id: i64,
    pub(super) collapsed: bool,
    /// Width of its chip on top.
    pub(super) chip: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Plan {
    pub(super) places: Vec<Place>,
    /// Length of the content along the axis it scrolls.
    pub(super) length: f32,
    /// Where the pinned area ends.
    pinned_end: f32,
    pinned: usize,
    total: usize,
}

/// Room kept open for what is being dragged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Hole {
    pub(super) slot: Slot,
    pub(super) count: usize,
}

enum Entry<'a> {
    Tab(&'a TabState, usize),
    Hole(usize),
}

pub(super) fn plan(
    tabs: &[TabState],
    moving: &[TabId],
    hole: Option<Hole>,
    groups: &[GroupShape],
    active: Option<TabId>,
    frame: Frame,
) -> Plan {
    let rest: Vec<&TabState> = tabs
        .iter()
        .filter(|tab| !moving.contains(&tab.id))
        .collect();
    let pinned = rest.iter().filter(|tab| tab.pinned).count();
    let hole_pins = hole.filter(|hole| hole.slot.pinned).map_or(0, |h| h.count);
    let mut plan = Plan {
        pinned,
        total: rest.len(),
        ..Plan::default()
    };
    let cells = pinned + hole_pins;
    // Pinned tabs first, around the hole.
    let hole_at = hole.map_or(usize::MAX, |hole| hole.slot.index.min(pinned));
    for (index, tab) in rest[..pinned].iter().enumerate() {
        let cell = if index >= hole_at {
            index + hole_pins
        } else {
            index
        };
        plan.places.push(Place {
            item: Item::Tab(tab.id),
            rect: pin_rect(cell, frame),
            group: None,
            index,
            count: 1,
        });
    }
    let mut at = 0.0;
    if cells > 0 {
        let last = pin_rect(cells - 1, frame);
        plan.pinned_end = match frame.form {
            Form::Top => last[0] + last[2],
            _ => last[1] + last[3],
        };
        at = plan.pinned_end + AREA_GAP;
    }

    let mut entries: Vec<Entry> = rest[pinned..]
        .iter()
        .enumerate()
        .map(|(offset, tab)| Entry::Tab(tab, pinned + offset))
        .collect();
    let open = hole.filter(|hole| !hole.slot.pinned);
    if let Some(hole) = open {
        let at = hole.slot.index.clamp(pinned, rest.len()) - pinned;
        entries.insert(at, Entry::Hole(hole.count));
    }

    let shape = |id: i64| {
        let known = groups.iter().find(|group| group.id == id);
        known.copied().unwrap_or(GroupShape {
            id,
            collapsed: false,
            chip: 40.0,
        })
    };
    let hidden =
        |tab: &TabState| tab.group.is_some_and(|id| shape(id).collapsed) && Some(tab.id) != active;
    let tab_width = top_width(&rest[pinned..], hidden, open, groups, at, frame);

    let mut current: Option<i64> = None;
    let mut line: Option<(i64, f32)> = None;
    let mut index = 0;
    while index < entries.len() {
        let group = match &entries[index] {
            Entry::Tab(tab, _) => tab.group,
            Entry::Hole(_) => open.and_then(|hole| hole.slot.group),
        };
        if group != current {
            plan.end_line(line.take(), at, frame);
            current = group;
            if let Some(id) = group {
                let first = entries[index..].iter().find_map(|entry| match entry {
                    Entry::Tab(_, index) => Some(*index),
                    Entry::Hole(_) => None,
                });
                let count = rest.iter().filter(|tab| tab.group == Some(id)).count();
                let length = match frame.form {
                    Form::Top => shape(id).chip,
                    Form::Rail => CELL,
                    Form::Rows => frame.row,
                };
                plan.places.push(Place {
                    item: Item::Header(id),
                    rect: along(at, length, 0.0, frame),
                    group: Some(id),
                    index: first.unwrap_or(rest.len()),
                    count,
                });
                at += length + GAP;
                line = Some((id, at));
            }
        }
        let indent = if group.is_some() { INDENT } else { 0.0 };
        let length = match frame.form {
            Form::Top => tab_width,
            Form::Rail => CELL,
            Form::Rows => frame.row,
        };
        match &entries[index] {
            Entry::Tab(tab, _) if hidden(tab) => {}
            Entry::Tab(tab, at_index) => {
                plan.places.push(Place {
                    item: Item::Tab(tab.id),
                    rect: along(at, length, indent, frame),
                    group,
                    index: *at_index,
                    count: 1,
                });
                at += length + GAP;
            }
            Entry::Hole(count) => {
                let hides = group.is_some_and(|id| shape(id).collapsed);
                if !hides {
                    at += (length + GAP) * *count as f32;
                }
            }
        }
        index += 1;
    }
    plan.end_line(line.take(), at, frame);
    plan.length = if entries.is_empty() {
        plan.pinned_end
    } else {
        at - GAP
    };
    plan
}

impl Plan {
    fn end_line(&mut self, line: Option<(i64, f32)>, at: f32, frame: Frame) {
        let Some((id, from)) = line else { return };
        let length = at - GAP - from;
        if length <= 0.0 {
            return;
        }
        let rect = match frame.form {
            Form::Top => [from, frame.row - 2.0, length, 2.0],
            Form::Rail => [0.0, from + 6.0, 2.0, length - 12.0],
            Form::Rows => [3.0, from + 4.0, 2.0, length - 8.0],
        };
        self.places.push(Place {
            item: Item::Line(id),
            rect,
            group: Some(id),
            index: 0,
            count: 0,
        });
    }

    pub(super) fn rect_of(&self, tab: TabId) -> Option<[f32; 4]> {
        self.places
            .iter()
            .find(|place| place.item == Item::Tab(tab))
            .map(|place| place.rect)
    }

    /// The place that something held at `rect` would take. `self` is the plan
    /// without it. Whole groups never land inside another group.
    pub(super) fn slot_at(&self, rect: [f32; 4], whole_group: bool, frame: Frame) -> Slot {
        let top = frame.form == Form::Top;
        let (start, length) = if top {
            (rect[0], rect[2])
        } else {
            (rect[1], rect[3])
        };
        let border = if self.pinned > 0 {
            self.pinned_end + AREA_GAP / 2.0
        } else {
            0.0
        };
        let in_pins = if self.pinned > 0 {
            start + length / 2.0 < border
        } else {
            // Nothing is pinned: past the first row on purpose.
            start < -8.0
        };
        if in_pins && !whole_group {
            return Slot {
                index: self.pin_at(rect, frame),
                pinned: true,
                group: None,
            };
        }
        let mut before: Option<&Place> = None;
        let mut after: Option<&Place> = None;
        for place in &self.places {
            if place.index < self.pinned && place.group.is_none() {
                continue;
            }
            if matches!(place.item, Item::Line(_)) {
                continue;
            }
            let (from, size) = span(place, top);
            if from + size / 2.0 < start {
                before = Some(place);
            } else {
                after = Some(place);
                break;
            }
        }
        let next_index = match (before, after) {
            (_, Some(next)) => next.index,
            (_, None) => self.total,
        };
        let Some(prev) = before else {
            return Slot {
                index: self.pinned,
                pinned: false,
                group: None,
            };
        };
        let group = prev.group;
        let inside = group.is_some() && after.is_some_and(|next| next.group == group);
        if whole_group {
            if !inside {
                return Slot {
                    index: next_index,
                    pinned: false,
                    group: None,
                };
            }
            // Past the end of the group that it hovers.
            let tail = self
                .places
                .iter()
                .find(|place| place.item == Item::Header(group.unwrap_or_default()));
            return Slot {
                index: tail.map_or(next_index, |head| head.index + head.count),
                pinned: false,
                group: None,
            };
        }
        let (from, size) = span(prev, top);
        // Right under the last tab of a group still counts as in it.
        let joins = inside || (group.is_some() && start < from + size + GAP + 1.0);
        let index = if matches!(prev.item, Item::Header(_)) && !inside {
            prev.index + prev.count
        } else {
            next_index
        };
        Slot {
            index,
            pinned: false,
            group: group.filter(|_| joins),
        }
    }

    fn pin_at(&self, rect: [f32; 4], frame: Frame) -> usize {
        let center = [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0];
        (0..=self.pinned)
            .min_by_key(|cell| {
                let [x, y, w, h] = pin_rect(*cell, frame);
                let (dx, dy) = (x + w / 2.0 - center[0], y + h / 2.0 - center[1]);
                (dx * dx + dy * dy) as i64
            })
            .unwrap_or(0)
    }
}

fn span(place: &Place, top: bool) -> (f32, f32) {
    if top {
        (place.rect[0], place.rect[2])
    } else {
        (place.rect[1], place.rect[3])
    }
}

fn along(at: f32, length: f32, indent: f32, frame: Frame) -> [f32; 4] {
    match frame.form {
        Form::Top => [at, 0.0, length, frame.row],
        Form::Rail => [(frame.width - CELL) / 2.0, at, CELL, length],
        Form::Rows => [indent, at, frame.width - indent, length],
    }
}

fn pin_rect(cell: usize, frame: Frame) -> [f32; 4] {
    match frame.form {
        Form::Top => [cell as f32 * (CELL + GAP), 0.0, CELL, frame.row],
        Form::Rail => [
            (frame.width - CELL) / 2.0,
            cell as f32 * (CELL + GAP),
            CELL,
            CELL,
        ],
        Form::Rows => {
            let columns = PIN_COLUMNS.max(((frame.width + PIN_GAP) / 60.0) as usize);
            let w = (frame.width - PIN_GAP * (columns - 1) as f32) / columns as f32;
            let (column, line) = (cell % columns, cell / columns);
            [
                column as f32 * (w + PIN_GAP),
                line as f32 * (PIN_HEIGHT + PIN_GAP),
                w,
                PIN_HEIGHT,
            ]
        }
    }
}

/// Tabs on top share the room that is left, within limits.
fn top_width(
    rest: &[&TabState],
    hidden: impl Fn(&TabState) -> bool,
    open: Option<Hole>,
    groups: &[GroupShape],
    from: f32,
    frame: Frame,
) -> f32 {
    let mut chips = 0.0;
    for group in groups {
        if rest.iter().any(|tab| tab.group == Some(group.id)) {
            chips += group.chip + GAP;
        }
    }
    let shown = rest.iter().filter(|tab| !hidden(tab)).count() + open.map_or(0, |hole| hole.count);
    let shown = shown.max(1) as f32;
    let room = frame.width - from - chips - GAP * (shown - 1.0);
    (room / shown).clamp(TAB_MIN, TAB_MAX).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: Frame = Frame {
        form: Form::Rows,
        width: 188.0,
        row: 32.0,
    };

    fn tabs(spec: &str) -> Vec<TabState> {
        spec.chars()
            .enumerate()
            .map(|(index, mark)| {
                let mut tab = TabState::new(TabId(index as u64 + 1));
                tab.pinned = mark == 'p';
                tab.group = mark.to_digit(10).map(i64::from);
                tab
            })
            .collect()
    }

    fn groups(collapsed: bool) -> Vec<GroupShape> {
        vec![GroupShape {
            id: 1,
            collapsed,
            chip: 60.0,
        }]
    }

    fn held(y: f32) -> [f32; 4] {
        [0.0, y, 188.0, 32.0]
    }

    #[test]
    fn rows_are_thirty_two_high_and_two_apart() {
        let plan = plan(&tabs("---"), &[], None, &[], None, ROWS);
        let ys: Vec<_> = plan.places.iter().map(|p| (p.rect[1], p.rect[3])).collect();
        assert_eq!(ys, [(0.0, 32.0), (34.0, 32.0), (68.0, 32.0)]);
        assert_eq!(plan.length, 100.0);
    }

    #[test]
    fn a_held_tab_starts_in_its_own_place_and_moves_past_half_a_row() {
        let tabs = tabs("----");
        for (index, id) in (1..=4).enumerate() {
            let plan = plan(&tabs, &[TabId(id)], None, &[], None, ROWS);
            let y = index as f32 * 34.0;
            assert_eq!(plan.slot_at(held(y), false, ROWS).index, index);
            assert_eq!(
                plan.slot_at(held(y + 18.0), false, ROWS).index,
                (index + 1).min(3)
            );
        }
    }

    #[test]
    fn the_end_of_a_group_joins_it_and_a_little_further_leaves() {
        // Header at 0, tabs at 34 and 68, then a loose one.
        let tabs = tabs("11--");
        let plan = plan(&tabs, &[TabId(4)], None, &groups(false), None, ROWS);
        let slot = |y| plan.slot_at(held(y), false, ROWS);
        assert_eq!(slot(60.0).group, Some(1));
        assert_eq!((slot(90.0).index, slot(90.0).group), (2, Some(1)));
        assert_eq!((slot(112.0).index, slot(112.0).group), (2, None));
        assert_eq!(slot(-1.0).group, None);
        assert_eq!(plan.slot_at(held(60.0), true, ROWS).index, 2);
    }

    #[test]
    fn a_collapsed_group_is_one_row_and_takes_tabs_at_its_end() {
        let tabs = tabs("11-");
        let plan = plan(&tabs, &[TabId(3)], None, &groups(true), None, ROWS);
        assert_eq!(plan.places.len(), 1);
        let slot = plan.slot_at(held(20.0), false, ROWS);
        assert_eq!((slot.index, slot.group), (2, Some(1)));
    }

    #[test]
    fn dragging_above_the_first_row_pins() {
        let first = plan(&tabs("--"), &[TabId(2)], None, &[], None, ROWS);
        assert!(first.slot_at(held(-10.0), false, ROWS).pinned);
        assert!(!first.slot_at(held(-2.0), false, ROWS).pinned);
        let pinned = plan(&tabs("pp-"), &[TabId(3)], None, &[], None, ROWS);
        let slot = pinned.slot_at([50.0, 2.0, 44.0, 32.0], false, ROWS);
        assert_eq!((slot.pinned, slot.index), (true, 1));
        assert!(!pinned.slot_at(held(46.0), false, ROWS).pinned);
    }

    #[test]
    fn a_hole_keeps_room() {
        let hole = Hole {
            slot: Slot {
                index: 1,
                pinned: false,
                group: None,
            },
            count: 2,
        };
        let plan = plan(&tabs("---"), &[TabId(3)], Some(hole), &[], None, ROWS);
        assert_eq!(plan.rect_of(TabId(2)).unwrap()[1], 102.0);
    }

    #[test]
    fn tabs_on_top_share_the_width_and_stop_shrinking() {
        let frame = |width| Frame {
            form: Form::Top,
            width,
            row: 32.0,
        };
        let few = plan(&tabs("--"), &[], None, &[], None, frame(1000.0));
        assert_eq!(few.places[0].rect[2], TAB_MAX);
        let many = plan(&tabs(&"-".repeat(40)), &[], None, &[], None, frame(1000.0));
        assert_eq!(many.places[0].rect[2], TAB_MIN);
        assert!(many.length > 1000.0);
    }
}
