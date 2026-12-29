//! Menus. Every item can carry an icon and the shortcut of its action.

use rune::{Color, El, Icon, ScrollSpec, Tx, col, el, row};

use super::*;
use crate::icons;
use crate::shell::on;
use crate::state::State;

const ITEM: f32 = 32.0;

pub(crate) struct Menu<'t> {
    t: &'t ThemeTokens,
    key: String,
    width: f32,
    rows: Vec<El>,
    /// A line is due before the next item. Kept back so that a menu never
    /// starts, ends or doubles with one.
    line: bool,
}

/// An item before it gets its handler.
#[derive(Default)]
pub(crate) struct Item {
    pub key: String,
    pub name: String,
    pub icon: Option<&'static Icon>,
    pub keys: Option<String>,
    pub note: Option<String>,
    pub off: bool,
    pub danger: bool,
    /// The name isn't ours: never put it in capitals.
    pub plain: bool,
    /// The item is a tick box. Tells screen readers; the icon is the caller's.
    pub ticked: Option<bool>,
}

impl Item {
    pub(crate) fn new(key: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            ..Self::default()
        }
    }
    /// An item for a named action, with its label and shortcut.
    pub(crate) fn action(s: &State, action: &str) -> Self {
        Self {
            key: format!("menu-{action}"),
            name: solene_core::actions::action_label(action).to_string(),
            keys: s.shortcut_label(action),
            ..Self::default()
        }
    }
    pub(crate) fn name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
    pub(crate) fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// A key that isn't bound to a named action.
    pub(crate) fn keys(mut self, keys: impl Into<String>) -> Self {
        self.keys = Some(keys.into());
        self
    }
    pub(crate) fn note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.off = !enabled;
        self
    }
    pub(crate) fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }
    /// A page title or another name that isn't ours.
    pub(crate) fn plain(mut self) -> Self {
        self.plain = true;
        self
    }
    pub(crate) fn ticked(mut self, ticked: bool) -> Self {
        self.ticked = Some(ticked);
        self
    }
    pub(crate) fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

impl<'t> Menu<'t> {
    pub(crate) fn new(t: &'t ThemeTokens, key: impl Into<String>) -> Self {
        Self {
            t,
            key: key.into(),
            width: 264.0,
            rows: Vec::new(),
            line: false,
        }
    }

    pub(crate) fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub(crate) fn line(mut self) -> Self {
        self.line = !self.rows.is_empty();
        self
    }

    /// Anything that isn't a plain item, such as the zoom row.
    pub(crate) fn custom(mut self, element: El) -> Self {
        if std::mem::take(&mut self.line) {
            self.rows.push(
                row()
                    .w_full()
                    .px(sp(self.t, 10.0))
                    .py(sp(self.t, 6.0))
                    .child(rule(self.t)),
            );
        }
        self.rows.push(element);
        self
    }

    /// A small heading above a block of items.
    pub(crate) fn title(self, title: impl Into<String>) -> Self {
        let t = self.t;
        self.custom(row().h(28.0).px(sp(t, 10.0)).center_y().child(words(
            t,
            title,
            size::TINY,
            STRONG,
            t.text_muted,
        )))
    }

    pub(crate) fn item(self, item: Item, press: impl Fn(&mut State, &mut Tx) + 'static) -> Self {
        let mark = item.icon.map(|which| {
            glyph(
                which,
                ICON,
                if item.danger {
                    self.t.danger
                } else {
                    self.t.text_secondary
                },
            )
        });
        self.push(item, mark, press)
    }

    /// An item that runs a named action.
    pub(crate) fn run(self, s: &State, action: &'static str, icon: &'static Icon) -> Self {
        self.item(Item::action(s, action).icon(icon), move |s, tx| {
            s.close_menu(Some(tx));
            crate::state::run_action(s, action, None, tx);
        })
    }

    /// An item with a tick when it is the chosen one.
    pub(crate) fn check(
        self,
        key: impl Into<String>,
        name: impl Into<String>,
        checked: bool,
        press: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> Self {
        let mark = if checked {
            glyph(&icons::CHECK, ICON, self.t.accent)
        } else {
            el().size(ICON, ICON)
        };
        self.push(Item::new(key, name), Some(mark), press)
    }

    /// An item with its own picture in front, such as a site's icon.
    pub(crate) fn marked(
        self,
        item: Item,
        mark: El,
        press: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> Self {
        self.push(item, Some(mark), press)
    }

    fn push(
        self,
        item: Item,
        mark: Option<El>,
        press: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> Self {
        let t = self.t;
        let ink = if item.danger { t.danger } else { t.text };
        let base = row()
            .key(item.key)
            .role("menuitem")
            .label(item.name.clone())
            .w_full()
            .h(ITEM)
            .px(sp(t, 10.0))
            .gap(sp(t, 10.0))
            .center_y();
        let mut base = pressable(
            t,
            rounded(t, base, item_radius(t)),
            Color::TRANSPARENT,
            !item.off,
        )
        .on_press(on(press));
        if !item.off {
            // Rune draws no focus ring in a menu: the row under the pointer or
            // the arrow keys lights up instead, one at a time.
            base = base.focus_highlight(t.control_hover);
        }
        if let Some(ticked) = item.ticked {
            base = base.checked(ticked);
        }
        if let Some(mark) = mark {
            base = base.child(mark);
        }
        let name = if item.plain {
            plain(t, item.name, size::BODY, MEDIUM, ink)
        } else {
            words(t, item.name, size::BODY, MEDIUM, ink)
        };
        base = base.child(name.grow(1.0).min_w(0.0).truncate().a11y_hidden());
        if let Some(note) = item.note {
            base = base.child(plain(t, note, size::SMALL, REGULAR, t.text_muted));
        }
        if let Some(keys) = item.keys {
            base = base
                .shortcut_hint(keys.clone())
                .child(number(t, keys, size::SMALL, REGULAR, t.text_muted).a11y_hidden());
        }
        self.custom(base)
    }

    pub(crate) fn build(self) -> El {
        let t = self.t;
        // The list scrolls when the window is too low for it.
        let list = col()
            .key(format!("{}-scroll", self.key))
            .w_full()
            .shrink()
            .min_h(0.0)
            .padding(POPOVER_PAD)
            .scroll(ScrollSpec::default())
            .children(self.rows);
        let menu = col()
            .role("menu")
            .w(self.width)
            .focus_group()
            .focus_group_wrap(true)
            .child(list);
        popover(t, self.key, menu)
    }
}
