//! Tabs nobody looks at give their memory back.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::Tx;
use solene_core::TabId;
use solene_services::tabs::{Pressure, SleepPolicy, TabFacts, system_pressure, tabs_to_sleep};

use super::row;
use crate::state::{State, host_of_url};

const EVERY: f64 = 30.0;

pub(crate) fn now() -> i64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |time| time.as_secs() as i64)
}

pub(super) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    if t < s.parts.tabs.sleep_check {
        return false;
    }
    let first = s.parts.tabs.sleep_check == 0.0;
    s.parts.tabs.sleep_check = t + EVERY;
    tx.wake_after(Duration::from_secs_f64(EVERY));
    if !first {
        s.rest_tabs(now(), system_pressure());
    }
    false
}

impl State {
    /// Put the tabs to sleep that are due. The state of their page is kept,
    /// so what was typed comes back with them.
    pub(super) fn rest_tabs(&mut self, now: i64, pressure: Pressure) {
        if !self.config.on("tabs.sleep") {
            return;
        }
        for tab in &mut self.browser.tabs {
            if tab.last_active == 0 {
                tab.last_active = now;
            }
        }
        let facts: Vec<TabFacts> = self
            .browser
            .tabs
            .iter()
            .map(|t| self.facts(t, now))
            .collect();
        let minutes = self.config.int("tabs.sleep_after").max(1) as u64;
        let policy = SleepPolicy {
            idle_after: Some(Duration::from_secs(minutes * 60)),
            keep_pinned: !self.config.on("tabs.sleep_pinned"),
        };
        for id in tabs_to_sleep(&facts, policy, pressure) {
            self.put_to_sleep(id, false);
        }
    }

    fn facts(&self, tab: &solene_core::TabState, now: i64) -> TabFacts {
        let page = tab.view.and_then(|view| self.page(view));
        let host = host_of_url(&tab.url);
        TabFacts {
            id: tab.id,
            idle: Duration::from_secs(now.saturating_sub(tab.last_active).max(0) as u64),
            visible: self.visible_tabs().contains(&tab.id),
            asleep: tab.view.is_none() || tab.is_loading(),
            pinned: tab.pinned,
            audible: row::plays(self, tab),
            capturing: page
                .is_some_and(|page| page.indicators.camera || page.indicators.microphone),
            // The engine doesn't tell, but it keeps the text for the way back,
            // and a tab whose state it can't keep stays awake.
            has_typed_text: false,
            downloading: !host.is_empty() && self.downloads_from(&host),
            kept_awake: false,
        }
    }

    /// Downloads only know their address, so a tab counts when its site matches.
    fn downloads_from(&self, host: &str) -> bool {
        self.downloads.entries.values().any(|entry| {
            entry.status == solene_engine::DownloadStatus::InProgress
                && host_of_url(&entry.url) == host
        })
    }

    /// Sleep now, because the user says so. The active tab makes way first.
    pub(super) fn sleep_tabs(&mut self, ids: &[TabId], tx: &mut Tx) {
        if self
            .browser
            .active_tab_id()
            .is_some_and(|active| ids.contains(&active))
        {
            // The other half of a split would keep them on screen.
            let mut away = self.visible_tabs();
            away.extend(ids);
            match self.tab_after_closing(&away) {
                Some(next) => self.select_tab(next),
                None => return,
            }
        }
        self.unpick();
        for id in ids {
            self.put_to_sleep(*id, true);
        }
        tx.motion(self.motion().standard());
    }
}
