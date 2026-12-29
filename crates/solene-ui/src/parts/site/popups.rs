//! Pop-ups: which may open, and the mark in the address field for the others.

use std::time::Duration;

use rune::{Align, El, HasPopup, Side, Tx, row};
use solene_core::{RequestId, TabId, ViewId};
use solene_engine::EngineCommand;
use solene_services::omnibox::display_url;

use super::names::{origin_key, site_name};
use crate::icons;
use crate::shell::on;
use crate::state::{PopupRequest, State, fallback_title, is_popup_url_allowed};
use crate::theme::ThemeTokens;
use crate::ui::{self, Item, Menu, sp};

/// The popover under the mark, by its key in `State::popover`.
pub(super) const MARK: &str = "popup-mark";
/// One gesture opens one window, and only right after it.
const GESTURE: Duration = Duration::from_millis(1500);
/// A page that keeps trying doesn't fill the list.
const KEEP: usize = 5;

pub(crate) struct Blocked {
    pub(super) url: String,
    activate: bool,
    /// The address of the page that tried.
    opener: String,
}

/// Pop-ups are allowed per origin, and what a private window allows stays there.
pub(crate) fn key(url: &str, private: bool) -> String {
    let origin = origin_key(url);
    if private {
        format!("private:{origin}")
    } else {
        origin
    }
}

impl State {
    pub(crate) fn on_popup_requested(
        &mut self,
        popup_id: RequestId,
        opener: Option<ViewId>,
        url: String,
        activate: bool,
        is_popup: bool,
        trusted: bool,
    ) -> bool {
        let opener_tab = opener
            .or_else(|| self.active_view())
            .and_then(|view| self.tab_for_view(view));
        let (opener_url, private) = opener_tab
            .and_then(|tab| self.browser.tab(tab))
            .map(|tab| (tab.url.clone(), tab.private))
            .unwrap_or((String::new(), self.private_window));
        let request_id = self.next_request();
        let recent_action = opener_tab.is_some_and(|tab| {
            self.window_has_focus()
                && self.browser.active_tab_id() == Some(tab)
                && self
                    .user_action_at
                    .get(&tab)
                    .is_some_and(|at| at.elapsed() < GESTURE)
        });
        // A link the user opened in a new tab comes this way too.
        let unasked = trusted && !recent_action && crate::parts::extras::is_quiet(self);
        if unasked || !is_popup_url_allowed(&url, &opener_url) {
            self.answer_popup(request_id, popup_id, false);
            return false;
        }
        let allowed = self.popup_allowlist.contains(&key(&opener_url, private))
            || crate::parts::privacy::popups_allowed(self, &opener_url);
        if trusted || recent_action || allowed {
            if !trusted
                && recent_action
                && let Some(tab) = opener_tab
            {
                self.user_action_at.remove(&tab);
            }
            // The tab is created when the engine answers with the view.
            let popup = PopupRequest {
                url,
                activate,
                is_popup,
                private,
            };
            self.expect_popup(request_id, popup);
            self.answer_popup(request_id, popup_id, true);
            return false;
        }
        self.answer_popup(request_id, popup_id, false);
        let Some(tab) = opener_tab else {
            return false;
        };
        let blocked = self.parts.site.popups.entry(tab).or_default();
        blocked.retain(|old| old.url != url);
        blocked.push(Blocked {
            url,
            activate,
            opener: opener_url,
        });
        if blocked.len() > KEEP {
            blocked.remove(0);
        }
        true
    }

    fn answer_popup(&mut self, request_id: RequestId, popup_id: RequestId, accept: bool) {
        self.send_untracked(EngineCommand::AnswerPopup {
            request_id,
            popup_id,
            accept,
        });
    }

    pub(crate) fn mark_user_action(&mut self) {
        if let Some(tab) = self.browser.active_tab_id() {
            self.user_action_at.insert(tab, std::time::Instant::now());
        }
    }

    pub(crate) fn blocked_popups(&self, tab: TabId) -> &[Blocked] {
        self.parts.site.popups.get(&tab).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn forget_blocked_popups(&mut self, tab: TabId) {
        self.parts.site.popups.remove(&tab);
    }

    /// Open what was blocked. The page can't reach it: that window is gone.
    pub(super) fn show_blocked_popup(&mut self, tab: TabId, index: usize) {
        let Some(list) = self.parts.site.popups.get_mut(&tab) else {
            return;
        };
        if index >= list.len() {
            return;
        }
        let popup = list.remove(index);
        if list.is_empty() {
            self.parts.site.popups.remove(&tab);
        }
        if popup.url.trim().is_empty() || !is_popup_url_allowed(&popup.url, &popup.opener) {
            return;
        }
        let private = self.browser.tab(tab).is_some_and(|tab| tab.private);
        let id = self.browser.new_tab("", "New Tab");
        if let Some(new) = self.browser.tab_mut(id) {
            new.private = private;
            let title = fallback_title(&popup.url);
            if !title.is_empty() {
                new.title = title;
            }
        }
        self.place_new_tab(id, Some(tab));
        if popup.activate {
            self.select_tab(id);
        }
        self.navigate_tab(id, popup.url);
    }

    /// Allow the site from now on, and open what it tried last.
    pub(crate) fn allow_popups_here(&mut self, tab: TabId) {
        let Some(last) = self.blocked_popups(tab).last() else {
            return;
        };
        let opener = last.opener.clone();
        let private = self.browser.tab(tab).is_some_and(|tab| tab.private);
        self.popup_allowlist.insert(key(&opener, private));
        // A private tab in a normal window leaves nothing behind.
        if !private || self.private_window {
            self.store
                .sites()
                .set(&opener, &solene_store::sites::POPUPS, Some(true));
        }
        let last = self.blocked_popups(tab).len() - 1;
        self.show_blocked_popup(tab, last);
        self.parts.site.popups.remove(&tab);
    }
}

/// How much of the address field the mark takes.
pub(crate) const MARK_WIDTH: f32 = 28.0;

pub(crate) fn mark(s: &State, t: &ThemeTokens) -> Option<El> {
    let tab = s.browser.active_tab_id()?;
    let blocked = s.blocked_popups(tab);
    let opener = &blocked.last()?.opener;
    let open = s.popover.as_deref() == Some(MARK);
    let name = match blocked.len() {
        1 => "Pop-up blocked".to_string(),
        many => format!("{many} pop-ups blocked"),
    };
    let base = row()
        .key(MARK)
        .role("button")
        .label(name.clone())
        .has_popup(HasPopup::Menu)
        .expanded(open)
        .size(ui::SMALL_CONTROL, ui::SMALL_CONTROL)
        .center()
        .on_press(on(|s: &mut State, tx: &mut Tx| s.toggle_popover(MARK, tx)));
    let rest = if open {
        t.control_pressed
    } else {
        rune::Color::TRANSPARENT
    };
    let mark = ui::pressable(t, ui::rounded(t, base, t.radius_button * 0.8), rest, true)
        .child(ui::glyph(&icons::APP_WINDOW, 14.0, t.accent))
        .transition(rune::Transition::scale(0.6).combined(rune::Transition::opacity()))
        .transition_motion(t.motion.standard(), t.motion.quick());
    let mut mark = ui::tooltip(t, mark, name, None, Side::Bottom);
    if open {
        let menu = list(t, tab, blocked, &site_name(opener));
        mark = mark.portal(
            ui::ROOT,
            menu.anchored_fit(MARK.to_string(), Side::Bottom, Align::End, 6.0)
                .origin(0.92, 0.0)
                .modal_tx(true, on(|s: &mut State, tx: &mut Tx| s.close_popover(tx))),
        );
    }
    Some(mark)
}

fn list(t: &ThemeTokens, tab: TabId, blocked: &[Blocked], site: &str) -> El {
    let about = if blocked.len() == 1 {
        "tried to open a pop-up"
    } else {
        "tried to open pop-ups"
    };
    let head = rune::col()
        .px(sp(t, 10.0))
        .pt(sp(t, 8.0))
        .pb(sp(t, 6.0))
        .gap(2.0)
        .w_full()
        .child(
            ui::plain(t, site, ui::size::BODY, ui::STRONG, t.text)
                .truncate_head()
                .max_w(276.0),
        )
        .child(ui::words(
            t,
            about,
            ui::size::SMALL,
            ui::REGULAR,
            t.text_muted,
        ));
    let mut menu = Menu::new(t, "popup-list").width(300.0).custom(head);
    for (index, popup) in blocked.iter().enumerate().rev() {
        let shown = display_url(&popup.url).text();
        let item = Item::new(format!("popup-show-{index}"), format!("Show {shown}"))
            .plain()
            .icon(&icons::EXTERNAL_LINK);
        menu = menu.item(item, move |s, tx| {
            s.close_popover(tx);
            s.show_blocked_popup(tab, index);
        });
    }
    menu.line()
        .item(
            Item::new("popup-always", "Always for this site").icon(&icons::CHECK),
            move |s, tx| {
                s.close_popover(tx);
                s.allow_popups_here(tab);
            },
        )
        .build()
        .label("Blocked pop-ups")
}
