//! The sidebar and the tabs on top.

use std::rc::Rc;

use rune::{
    Color, Cursor, Cx, Drag, El, Key, KeyEvent, Orientation, Phase, ScrollSpec, Side, Tx, col, el,
    row,
};
use solene_core::{Density, SidebarSide, TabId};
use solene_store::TabGroup;

use super::layout::{self, Form, Frame, Hole, Item, Place, Plan};
use super::row::Tab;
use super::{groups, menu};
use crate::icons;
use crate::shell::{Shell, on, on_drag, on_key};
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, MEDIUM, size};

/// Around the list, so that tab, gap and page card line up.
pub(super) const PAD: f32 = 6.0;
/// Room inside the list for the focus ring of the first row.
pub(super) const RING: f32 = 3.0;
pub(crate) const TAB_BAR_HEIGHT: f32 = 36.0;
const BAR_ROW: f32 = 32.0;

impl State {
    pub(super) fn tab_frame(&self, width: f32) -> Frame {
        let row = match self.config.appearance.density {
            Density::Compact => 28.0,
            Density::Normal => 32.0,
            Density::Roomy => 36.0,
        };
        if self.config.layout.tabs == solene_core::TabsLayout::Horizontal {
            return Frame {
                form: Form::Top,
                width: self.parts.tabs.bar_width.get(),
                row: BAR_ROW,
            };
        }
        Frame {
            form: if width <= crate::state::SIDEBAR_COLLAPSED {
                Form::Rail
            } else {
                Form::Rows
            },
            width: width - PAD * 2.0,
            row,
        }
    }

    pub(super) fn plan(&self, frame: Frame, moving: &[TabId], hole: Option<Hole>) -> Plan {
        layout::plan(
            &self.browser.tabs,
            moving,
            hole,
            &self.group_shapes(),
            self.browser.active_tab_id(),
            frame,
        )
    }

    /// Tabs as the user sees them, without those in collapsed groups.
    pub(super) fn shown_tabs(&self) -> Vec<TabId> {
        let plan = self.plan(self.tab_frame(self.drawn_sidebar_width()), &[], None);
        plan.places
            .iter()
            .filter_map(|place| match place.item {
                Item::Tab(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    /// The side where a hint next to the sidebar has room.
    pub(super) fn away_from_sidebar(&self) -> Side {
        match self.config.layout.sidebar_side {
            SidebarSide::Left => Side::Right,
            SidebarSide::Right => Side::Left,
        }
    }
}

/// The sidebar. Its place in the layout has the final width at once, also
/// while the grip is held, so the page is measured once.
pub(crate) fn sidebar(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let (kept, width) = (s.effective_sidebar_width(), s.drawn_sidebar_width());
    let left = s.config.layout.sidebar_side == SidebarSide::Left;
    let panel = col()
        .key("sidebar")
        .role("navigation")
        .label("Tabs")
        .absolute(if left { 0.0 } else { kept - width }, 0.0)
        .w(width)
        .h_full()
        .pt(PAD - RING)
        .pb(PAD)
        .child(list(s, t, cx, width));
    let panel = match t.shell_part(t.sidebar_bg) {
        Some(fill) => panel.fill(fill),
        None => panel,
    };
    let grip = grip(s, t, left).absolute(
        if left {
            width - 4.0
        } else {
            kept - width - 2.0
        },
        0.0,
    );
    el().key("sidebar-wrap")
        .w(kept)
        .shrink_by(0.0)
        .h_full()
        .child(panel)
        .child(grip)
}

fn list(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, width: f32) -> El {
    let frame = s.tab_frame(width);
    let plan = s.plan_now(frame);
    let content = content(s, t, cx, &plan, frame)
        .orientation(Orientation::Vertical)
        .ml(PAD)
        .w(frame.width)
        .h(plan.length);
    let scroll = Rc::clone(&s.parts.tabs.scroll);
    let view = col()
        .key("tab-list")
        .w(width)
        .pt(RING)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(16.0)
        .scroll_margin(24.0)
        .on_scroll_offset(move |at| scroll.set(at.offset[1]))
        .child(content);
    let button = new_tab(s, t, frame);
    let below = el()
        .key("tab-space")
        .w_full()
        .grow(1.0)
        .min_h(8.0)
        .on_double_press(on(|s, tx| s.open_tab(tx)))
        .on_middle_press(on(|s, tx| s.open_tab(tx)))
        .on_secondary_press(crate::shell::on1(|s, at: rune::PointerPress, tx| {
            menu::open(s, menu::About::Space, [at.x, at.y], tx);
        }))
        .no_focus_ring();
    let area = col()
        .key("tab-area")
        .w_full()
        .h_full()
        .child(view)
        .child(
            row()
                .w_full()
                .px(PAD)
                .pt(if plan.length > 0.0 { layout::GAP } else { 0.0 })
                .child(button),
        )
        .child(below);
    super::drag::target(cx, area)
}

fn content(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>, plan: &Plan, frame: Frame) -> El {
    let mut content = el()
        .key("tab-rows")
        .role("tablist")
        .label("Tabs")
        .focus_group();
    if s.parts.tabs.held.is_some() || s.parts.tabs.guest.is_some() {
        // Nothing lights up under what is being carried.
        content = content.inert();
    }
    let active = s.browser.active_tab_id();
    for pair in s.split_pairs() {
        content = content.children(together(t, plan, pair));
    }
    // One marker for all tabs, under them. It slides to the active one.
    if let Some(rect) = active.and_then(|id| plan.rect_of(id)) {
        let marker = el()
            .key("tab-marker")
            .absolute(rect[0], rect[1])
            .size(rect[2], rect[3])
            .a11y_hidden();
        content = content.child(raised(t, marker));
    }
    let groups = s.groups_here();
    let count = s.browser.tabs.len();
    for Place { item, rect, .. } in &plan.places {
        let element = match item {
            Item::Tab(id) => {
                let Some(index) = s.browser.index_of(*id) else {
                    continue;
                };
                let tab = Tab {
                    tab: &s.browser.tabs[index],
                    active: active == Some(*id),
                    picked: s.parts.tabs.picked.contains(id),
                    frame,
                    index,
                    count,
                };
                let id = *id;
                let element = tab.build(s, t, *rect).on_secondary_press(crate::shell::on1(
                    move |s, at: rune::PointerPress, tx| {
                        menu::open(s, menu::About::Tab(id), [at.x, at.y], tx);
                    },
                ));
                super::preview::watch(s, super::drag::source(s, cx, element, id, frame), id)
            }
            Item::Header(id) => {
                let Some(group) = groups.iter().find(|group| group.id == *id) else {
                    continue;
                };
                let element = header(s, t, group, *rect, frame, None);
                super::drag::group_source(s, cx, element, *id, frame)
            }
            Item::Line(id) => {
                let name = groups.iter().find(|group| group.id == *id);
                let ink = groups::colour(t, name.map_or("", |group| &group.colour));
                el().key(format!("group-line-{id}"))
                    .absolute(rect[0], rect[1])
                    .size(rect[2], rect[3])
                    .radius(ui::radius(t, 1.0))
                    .fill(ink.alpha(0.7))
                    .a11y_hidden()
            }
        };
        content = content.child(element);
    }
    content
}

/// The ground under two tabs that share the page area.
fn together(t: &ThemeTokens, plan: &Plan, pair: [TabId; 2]) -> Vec<El> {
    let rects: Vec<_> = pair.iter().filter_map(|id| plan.rect_of(*id)).collect();
    let ground = |rect: [f32; 4], name: String| {
        let base = el()
            .key(name)
            .absolute(rect[0], rect[1])
            .size(rect[2], rect[3])
            .fill(t.tab_hover_bg)
            .a11y_hidden();
        ui::rounded(t, base, t.radius_tab)
    };
    let name = format!("split-{}-{}", pair[0].get(), pair[1].get());
    if let [a, b] = rects[..] {
        let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
        let w = (a[0] + a[2]).max(b[0] + b[2]) - x;
        let h = (a[1] + a[3]).max(b[1] + b[3]) - y;
        let gap = 2.0 * layout::GAP;
        let below = h <= a[3] + b[3] + gap && a[0] == b[0];
        let beside = w <= a[2] + b[2] + gap && a[1] == b[1];
        if below || beside {
            return vec![ground([x, y, w, h], name)];
        }
    }
    let each = rects.into_iter().enumerate();
    each.map(|(half, rect)| ground(rect, format!("{name}-{half}")))
        .collect()
}

/// The surface of the active tab.
pub(super) fn raised(t: &ThemeTokens, element: El) -> El {
    let element = ui::rounded(t, element, t.radius_tab).fill(t.tab_active_bg);
    if t.dark {
        element
    } else {
        element.box_shadow(ui::shadow(1.0, 3.0, 0.0, 0.10))
    }
}

pub(super) fn header(
    s: &State,
    t: &ThemeTokens,
    group: &TabGroup,
    rect: [f32; 4],
    frame: Frame,
    // How many tabs, when it hangs under the pointer.
    held: Option<usize>,
) -> El {
    let id = group.id;
    let name = groups::name(group);
    let ink = groups::colour(t, &group.colour);
    let count = held.unwrap_or_else(|| s.group_tabs(id).len());
    let folded = group.collapsed || held.is_some();
    let base = row()
        .key(format!("group-{id}"))
        .role("button")
        .label(format!("Group {name}"))
        .description(format!("{count} tabs"))
        .expanded(!group.collapsed)
        .absolute(rect[0], rect[1])
        .size(rect[2], rect[3])
        .center_y()
        .hover_group();
    let base = ui::pressable(
        t,
        ui::rounded(t, base, t.radius_tab),
        Color::TRANSPARENT,
        true,
    )
    .hover(t.tab_hover_bg)
    .on_press(on(move |s, tx| {
        s.toggle_group(id);
        tx.motion(s.motion().standard());
    }))
    .on_secondary_press(crate::shell::on1(move |s, at: rune::PointerPress, tx| {
        menu::open(s, menu::About::Group(id), [at.x, at.y], tx);
    }));
    let dot = |size: f32| {
        el().size(size, size)
            .radius(ui::radius(t, size / 2.0))
            .fill(ink)
            .a11y_hidden()
    };
    if frame.form == Form::Rail {
        let badge = if folded {
            row()
                .size(24.0, 24.0)
                .center()
                .radius(ui::radius(t, 7.0))
                .fill(ink.alpha(if t.dark { 0.24 } else { 0.18 }))
                .child(ui::number(
                    t,
                    count.to_string(),
                    size::TINY,
                    MEDIUM,
                    t.tab_text,
                ))
                .a11y_hidden()
        } else {
            dot(8.0)
        };
        return base
            .center()
            .child(badge)
            .help(name)
            .help_side(s.away_from_sidebar());
    }
    if s.parts.tabs.renaming == Some(id) {
        return super::rename::field(s, t, group, rect, frame);
    }
    let small = frame.form == Form::Top;
    let label = ui::plain(t, name, size::SMALL, ui::STRONG, t.tab_text)
        .min_w(0.0)
        .truncate_fade()
        .a11y_hidden();
    let base = base
        .px(if small { 10.0 } else { 12.0 })
        .gap(if small { 7.0 } else { 14.0 })
        .child(dot(8.0));
    if small {
        return base.child(label);
    }
    let chevron = if folded {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let mut base = base.child(label.grow(1.0));
    if folded {
        base = base.child(ui::number(
            t,
            count.to_string(),
            size::SMALL,
            ui::REGULAR,
            t.tab_text_muted,
        ));
    }
    base.child(ui::glyph(chevron, 14.0, t.tab_text_muted).group_opacity(0.55, 1.0))
}

fn new_tab(s: &State, t: &ThemeTokens, frame: Frame) -> El {
    let name = if s.private_window {
        "New private tab"
    } else {
        "New tab"
    };
    let cell = frame.form != Form::Rows;
    let base = row()
        .key("new-tab")
        .role("button")
        .label(name)
        .h(if cell { layout::CELL } else { frame.row })
        .center_y()
        .gap(10.0);
    let base = ui::pressable(
        t,
        ui::rounded(t, base, t.radius_tab),
        Color::TRANSPARENT,
        true,
    )
    .hover(t.tab_hover_bg)
    .on_press(on(|s, tx| s.open_tab(tx)))
    .child(ui::glyph(&icons::PLUS, ui::ICON, t.tab_text_muted));
    let keys = s.shortcut_label("tab.new");
    if cell {
        let side = if frame.form == Form::Top {
            Side::Bottom
        } else {
            s.away_from_sidebar()
        };
        return ui::tooltip(
            t,
            base.w(layout::CELL).center(),
            name.to_string(),
            keys,
            side,
        );
    }
    let base = base.w_full().px(8.0).child(
        ui::words(t, name, size::BODY, MEDIUM, t.tab_text_muted)
            .grow(1.0)
            .min_w(0.0)
            .truncate_fade()
            .a11y_hidden(),
    );
    match keys {
        Some(keys) => base
            .help_keys(ui::split_keys(&keys))
            .help_side(Side::Bottom),
        None => base,
    }
}

/// Tabs on top of the page.
pub(crate) fn tab_bar(s: &State, t: &ThemeTokens, cx: &mut Cx<Shell>) -> El {
    let (window, _) = cx.window_size();
    let room = window - PAD * 2.0 - layout::CELL - layout::GAP;
    s.parts.tabs.bar_width.set(room.max(100.0));
    let frame = s.tab_frame(0.0);
    let plan = s.plan_now(frame);
    let content = content(s, t, cx, &plan, frame)
        .orientation(Orientation::Horizontal)
        .shrink_by(0.0)
        .w(plan.length)
        .h(BAR_ROW);
    let scroll = Rc::clone(&s.parts.tabs.scroll);
    let view = row()
        .key("tab-list")
        .h(BAR_ROW)
        .shrink()
        .min_w(0.0)
        .scroll_x()
        .scroll_edge_fade(16.0)
        .scroll_margin(24.0)
        .on_scroll_offset(move |at| scroll.set(at.offset[0]))
        .child(content);
    let space = el()
        .key("tab-space")
        .grow(1.0)
        .h_full()
        .on_double_press(on(|s, tx| s.open_tab(tx)))
        .on_middle_press(on(|s, tx| s.open_tab(tx)))
        .on_secondary_press(crate::shell::on1(|s, at: rune::PointerPress, tx| {
            menu::open(s, menu::About::Space, [at.x, at.y], tx);
        }))
        .no_focus_ring();
    let bar = row()
        .key("tab-bar")
        .role("navigation")
        .label("Tabs")
        .w_full()
        .h(TAB_BAR_HEIGHT)
        .px(PAD)
        .center_y()
        .child(view)
        .child(el().pl(layout::GAP).child(new_tab(s, t, frame)))
        .child(space);
    let bar = match t.shell_part(t.sidebar_bg) {
        Some(fill) => bar.fill(fill),
        None => bar,
    };
    super::drag::target(cx, bar)
}

/// Drag it to make the sidebar wider or narrower, far in to show only icons.
fn grip(s: &State, t: &ThemeTokens, left: bool) -> El {
    let held = s.parts.tabs.live_width.is_some();
    let line = el()
        .ml(2.0)
        .size(2.0, 28.0)
        .radius(ui::radius(t, 1.0))
        .fill(t.text.alpha(0.28))
        .a11y_hidden();
    let line = if held {
        line
    } else {
        line.group_opacity(0.0, 1.0)
    };
    row()
        .key("sidebar-grip")
        .role("slider")
        .orientation(Orientation::Horizontal)
        .label("Sidebar width")
        .a11y_value(format!("{:.0} pixels", s.drawn_sidebar_width()))
        .w(6.0)
        .h_full()
        .cursor(Cursor::ResizeEw)
        .focusable(true)
        .hover_group()
        .center_y()
        .child(line)
        .on_drag(on_drag(
            |s: &mut State, drag: &mut Drag, tx: &mut Tx| match drag.phase {
                Phase::Down if drag.clicks == 2 => s.reset_sidebar_width(tx),
                Phase::Down => {
                    s.hold_page_size(true);
                    s.sidebar_drag_start();
                }
                Phase::Move => s.sidebar_drag_to(drag.dx),
                Phase::Up => {
                    s.hold_page_size(false);
                    s.sidebar_drag_end(drag.cancelled(), tx);
                }
            },
        ))
        .on_key(on_key(move |s: &mut State, event: &KeyEvent, tx| {
            let by = match event.key {
                Key::Left => -10.0,
                Key::Right => 10.0,
                _ => return false,
            };
            s.resize_sidebar_by(if left { by } else { -by });
            tx.motion(s.motion().quick());
            true
        }))
}
