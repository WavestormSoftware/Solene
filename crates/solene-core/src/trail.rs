//! One history per tab that holds web pages and Solene's own pages together.
//!
//! The engine keeps its own list for a web view. Solene's pages sit between
//! stretches of that list: a trail is a row of stops, where a web stop covers
//! the engine entries `first..=last`. Opening Settings leaves the web view
//! alive, so going back shows the page exactly as it was.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum Stop {
    Web {
        /// Unknown until the engine reports where the navigation landed.
        first: Option<u32>,
        /// Set once another stop follows.
        last: Option<u32>,
        url: String,
        title: String,
        /// A page was there once, so the stop is not only a download.
        #[serde(default)]
        arrived: bool,
    },
    Internal {
        url: String,
        title: String,
    },
}

/// What the browser has to do after a step through the trail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Show this Solene page; the web view stays as it is, out of sight.
    Internal { url: String, title: String },
    /// Show the web view, after moving its own history by `delta`.
    Web {
        delta: i32,
        url: String,
        title: String,
    },
}

/// One page behind or ahead, for the menu on the back and forward buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    stop: usize,
    /// Where it is in the engine's own list; `None` for Solene's pages.
    pub position: Option<u32>,
    /// Empty when only the engine knows which page this is.
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trail {
    stops: Vec<Stop>,
    at: usize,
    position: u32,
    length: u32,
    /// The next position report answers a step we asked for.
    stepping: bool,
}

impl Trail {
    pub fn internal(url: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            stops: vec![Stop::Internal {
                url: url.into(),
                title: title.into(),
            }],
            at: 0,
            position: 0,
            length: 0,
            stepping: false,
        }
    }

    pub fn web(url: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            stops: vec![Stop::Web {
                first: None,
                last: None,
                url: url.into(),
                title: title.into(),
                arrived: false,
            }],
            at: 0,
            position: 0,
            length: 0,
            stepping: false,
        }
    }

    /// A page that comes back from a snapshot, with its earlier entries.
    pub fn restored(url: impl Into<String>, title: impl Into<String>) -> Self {
        let mut trail = Self::web(url, title);
        if let Stop::Web { first, .. } = &mut trail.stops[0] {
            *first = Some(0);
        }
        trail
    }

    /// Whether a trail read from disk can be used.
    pub fn is_valid(&self) -> bool {
        self.at < self.stops.len()
    }

    pub fn shows_web(&self) -> bool {
        matches!(self.stops[self.at], Stop::Web { .. })
    }

    /// Whether any stop needs the web view.
    pub fn has_web(&self) -> bool {
        self.stops
            .iter()
            .any(|stop| matches!(stop, Stop::Web { .. }))
    }

    pub fn open_internal(&mut self, new_url: &str, new_title: &str) {
        if let Stop::Internal { url, title } = &mut self.stops[self.at]
            && url == new_url
        {
            *title = new_title.to_string();
            return;
        }
        let position = self.position;
        if let Stop::Web { last, .. } = &mut self.stops[self.at] {
            *last = Some(position);
        }
        self.push(Stop::Internal {
            url: new_url.to_string(),
            title: new_title.to_string(),
        });
    }

    /// The user goes to a web address in this tab.
    pub fn open_web(&mut self, new_url: &str, new_title: &str) {
        self.stepping = false;
        if self.shows_web() {
            self.set_page(new_url, new_title);
            return;
        }
        self.push(Stop::Web {
            first: None,
            last: None,
            url: new_url.to_string(),
            title: new_title.to_string(),
            arrived: false,
        });
    }

    /// The web view finished loading a page.
    pub fn arrived(&mut self, page: &str) {
        let at = self.view_stop();
        if page != "about:blank"
            && let Some(Stop::Web { arrived, .. }) = at.map(|at| &mut self.stops[at])
        {
            *arrived = true;
        }
    }

    fn push(&mut self, stop: Stop) {
        self.stops.truncate(self.at + 1);
        self.stops.push(stop);
        self.at += 1;
    }

    /// Remember what the web view shows, also while it is out of sight.
    pub fn set_page(&mut self, new_url: &str, new_title: &str) {
        let at = self.view_stop();
        if let Some(Stop::Web { url, title, .. }) = at.map(|at| &mut self.stops[at]) {
            if !new_url.is_empty() {
                *url = new_url.to_string();
            }
            if !new_title.is_empty() {
                *title = new_title.to_string();
            }
        }
    }

    /// The address and title of the page in the web view.
    pub fn page(&self) -> Option<(&str, &str)> {
        match &self.stops[self.view_stop()?] {
            Stop::Web { url, title, .. } => Some((url, title)),
            Stop::Internal { .. } => None,
        }
    }

    /// The stop the web view is at. That is this one when it is a page, else
    /// the one that holds the engine's position.
    fn view_stop(&self) -> Option<usize> {
        if self.shows_web() {
            return Some(self.at);
        }
        let holds = |stop: &Stop| {
            matches!(stop, Stop::Web { first: Some(first), last, .. }
                if *first <= self.position && last.is_none_or(|last| self.position <= last))
        };
        self.stops.iter().rposition(holds).or_else(|| {
            (0..self.at)
                .rev()
                .find(|at| matches!(self.stops[*at], Stop::Web { .. }))
        })
    }

    /// The engine reports where it is in its own list.
    pub fn moved(&mut self, position: u32, length: u32) {
        let before = self.position;
        let stepped = std::mem::take(&mut self.stepping);
        self.position = position;
        self.length = length.max(position + 1);
        let at = self.at;
        if !self.shows_web() {
            // The page moved on while one of ours was in front of it.
            if position != before {
                self.position = before;
                let stop = self.view_stop();
                self.position = position;
                if let Some(Stop::Web { last, .. }) = stop.map(|at| &mut self.stops[at]) {
                    *last = Some(position);
                }
            }
            return;
        }
        let Stop::Web { first, last, .. } = &mut self.stops[at] else {
            return;
        };
        let Some(start) = *first else {
            *first = Some(position);
            return;
        };
        if position < start {
            // A page called history.back() past our stop.
            let earlier = (0..at).rev().find(|at| {
                matches!(self.stops[*at], Stop::Web { first: Some(first), .. } if first <= position)
            });
            match earlier {
                Some(earlier) => self.at = earlier,
                None => {
                    if let Stop::Web { first, .. } = &mut self.stops[at] {
                        *first = Some(position);
                    }
                }
            }
        } else if !stepped && position != before {
            // A new page replaces everything ahead of it.
            *last = None;
            self.stops.truncate(at + 1);
        }
    }

    pub fn can_go_back(&self) -> bool {
        match &self.stops[self.at] {
            Stop::Web { first, .. } if self.position > first.unwrap_or(self.position) => true,
            _ => self.at > 0,
        }
    }

    pub fn can_go_forward(&self) -> bool {
        self.web_ahead() || self.at + 1 < self.stops.len()
    }

    /// Whether the next step forward stays inside this web stop.
    fn web_ahead(&self) -> bool {
        match &self.stops[self.at] {
            Stop::Web { last, .. } => self.position < last.unwrap_or(self.length.saturating_sub(1)),
            Stop::Internal { .. } => false,
        }
    }

    pub fn back(&mut self) -> Option<Step> {
        if let Stop::Web { first, .. } = &self.stops[self.at]
            && self.position > first.unwrap_or(self.position)
        {
            return Some(self.step(-1));
        }
        self.at = self.at.checked_sub(1)?;
        let delta = match &self.stops[self.at] {
            Stop::Web { last, .. } => offset(self.position, last.unwrap_or(self.position)),
            Stop::Internal { .. } => 0,
        };
        Some(self.step(delta))
    }

    pub fn forward(&mut self) -> Option<Step> {
        if self.web_ahead() {
            return Some(self.step(1));
        }
        if self.at + 1 >= self.stops.len() {
            return None;
        }
        self.at += 1;
        let delta = match &self.stops[self.at] {
            Stop::Web { first, .. } => offset(self.position, first.unwrap_or(self.position)),
            Stop::Internal { .. } => 0,
        };
        Some(self.step(delta))
    }

    /// The pages behind this one, nearest first.
    pub fn behind(&self) -> Vec<Place> {
        let mut places = Vec::new();
        for (index, stop) in self.stops[..=self.at].iter().enumerate().rev() {
            let current = index == self.at;
            match stop {
                Stop::Internal { .. } if !current => places.push(self.place(index, None)),
                Stop::Internal { .. } => {}
                Stop::Web { first, last, .. } => {
                    let end = if current {
                        self.position
                    } else {
                        last.unwrap_or(self.position) + 1
                    };
                    let start = first.unwrap_or(if current { end } else { end - 1 });
                    places.extend((start..end).rev().map(|at| self.place(index, Some(at))));
                }
            }
        }
        places
    }

    /// The pages ahead of this one, nearest first.
    pub fn ahead(&self) -> Vec<Place> {
        let mut places = Vec::new();
        for (index, stop) in self.stops.iter().enumerate().skip(self.at) {
            let current = index == self.at;
            match stop {
                Stop::Internal { .. } if !current => places.push(self.place(index, None)),
                Stop::Internal { .. } => {}
                Stop::Web { first, last, .. } => {
                    let start = if current {
                        self.position + 1
                    } else {
                        first.unwrap_or(self.position)
                    };
                    let end = last.map_or(self.length, |last| last + 1);
                    let end = if current { end } else { end.max(start + 1) };
                    places.extend((start..end).map(|at| self.place(index, Some(at))));
                }
            }
        }
        places
    }

    fn place(&self, stop: usize, position: Option<u32>) -> Place {
        let (url, title) = match &self.stops[stop] {
            Stop::Internal { url, title } => (url.clone(), title.clone()),
            // The stop remembers the page it was left at.
            Stop::Web {
                last, url, title, ..
            } if stop != self.at && last.or(position) == position => (url.clone(), title.clone()),
            Stop::Web { .. } => Default::default(),
        };
        Place {
            stop,
            position,
            url,
            title,
        }
    }

    /// Go straight to a place from [`Self::behind`] or [`Self::ahead`]. `None`
    /// when the trail has changed since.
    pub fn jump(&mut self, place: &Place) -> Option<Step> {
        let valid = match (self.stops.get(place.stop)?, place.position) {
            (Stop::Internal { url, .. }, None) => *url == place.url,
            (Stop::Web { first, last, .. }, Some(position)) => {
                position >= first.unwrap_or(0) && last.is_none_or(|last| position <= last)
            }
            _ => false,
        };
        if !valid {
            return None;
        }
        self.at = place.stop;
        if let Stop::Web { url, title, .. } = &mut self.stops[self.at]
            && !place.url.is_empty()
        {
            url.clone_from(&place.url);
            title.clone_from(&place.title);
        }
        let delta = place.position.map_or(0, |to| offset(self.position, to));
        Some(self.step(delta))
    }

    fn step(&mut self, delta: i32) -> Step {
        match &self.stops[self.at] {
            Stop::Internal { url, title } => Step::Internal {
                url: url.clone(),
                title: title.clone(),
            },
            Stop::Web { url, title, .. } => {
                self.stepping = delta != 0;
                Step::Web {
                    delta,
                    url: url.clone(),
                    title: title.clone(),
                }
            }
        }
    }

    /// Whether the page was asked for but never arrived, because `file` is a
    /// download. A new web view starts with an empty page of its own.
    pub fn is_empty_page(&self, file: &str) -> bool {
        matches!(&self.stops[self.at], Stop::Web { first, url, arrived: false, .. }
            if first.is_none() || (*first == Some(self.position) && (url == "about:blank" || url == file)))
    }

    /// The address was a file to download: forget the stop made for it.
    pub fn take_back(&mut self, file: &str) -> Option<Step> {
        if self.at == 0 || !self.is_empty_page(file) {
            return None;
        }
        self.stops.remove(self.at);
        self.at -= 1;
        Some(self.step(0))
    }

    /// The web view is gone (closed, or put to sleep). Its entries go with it
    /// unless a snapshot brings them back.
    pub fn forget_engine_entries(&mut self) {
        self.position = 0;
        self.length = 0;
        self.stepping = false;
        let at = self.at;
        for (index, stop) in self.stops.iter_mut().enumerate() {
            if let Stop::Web { first, last, .. } = stop {
                *first = None;
                *last = (index != at).then_some(0);
            }
        }
    }
}

fn offset(from: u32, to: u32) -> i32 {
    (i64::from(to) - i64::from(from)).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> Trail {
        Trail::internal("solene://newtab", "New Tab")
    }

    #[test]
    fn a_download_leaves_no_stop_behind() {
        const FILE: &str = "https://a.example/file.zip";
        let mut trail = start();
        assert!(trail.take_back(FILE).is_none());
        trail.open_web(FILE, "");
        assert_eq!(url(trail.take_back(FILE)).0, "solene://newtab");
        assert!(!trail.can_go_back() && !trail.can_go_forward());

        trail.open_web(FILE, "");
        trail.moved(0, 1);
        assert!(trail.take_back(FILE).is_some());

        trail.open_web(FILE, "");
        trail.moved(0, 1);
        trail.set_page("about:blank", "");
        assert!(trail.take_back(FILE).is_some());

        trail.open_web("https://a.example/", "A");
        trail.moved(1, 2);
        assert!(trail.take_back(FILE).is_none());

        // A link on the first page, which stays where it is.
        let mut trail = start();
        trail.open_web("https://a.example/", "A");
        trail.moved(0, 1);
        trail.arrived("about:blank");
        trail.arrived("https://a.example/");
        trail.set_page(FILE, "");
        assert!(!trail.is_empty_page(FILE) && trail.take_back(FILE).is_none());
    }

    fn url(step: Option<Step>) -> (String, i32) {
        match step.expect("a step") {
            Step::Internal { url, .. } => (url, 0),
            Step::Web { url, delta, .. } => (url, delta),
        }
    }

    #[test]
    fn a_place_in_the_menu_leads_straight_there() {
        let mut t = start();
        t.open_web("a", "A");
        t.moved(0, 1);
        t.set_page("b", "B");
        t.moved(1, 2);
        t.open_internal("solene://settings", "Settings");
        t.open_web("c", "C");
        t.moved(2, 3);

        let behind = t.behind();
        let urls: Vec<&str> = behind.iter().map(|place| place.url.as_str()).collect();
        // Solene left the web at b; what came before only the engine knows.
        assert_eq!(urls, ["solene://settings", "b", "", "solene://newtab"]);
        assert_eq!(behind[2].position, Some(0));
        assert!(t.ahead().is_empty());

        assert_eq!(t.jump(&behind[2]).map(|step| url(Some(step)).1), Some(-2));
        t.moved(0, 3);
        let ahead = t.ahead();
        let positions: Vec<_> = ahead.iter().map(|place| place.position).collect();
        assert_eq!(positions, [Some(1), None, Some(2)]);
        assert_eq!(url(t.jump(&ahead[1])), ("solene://settings".into(), 0));
    }

    #[test]
    fn a_place_from_an_old_menu_is_refused() {
        let mut t = start();
        t.open_web("a", "A");
        t.moved(0, 1);
        t.open_internal("solene://settings", "Settings");
        let old = t.behind();
        t.back();
        t.back();
        t.open_internal("solene://history", "History");
        let before = t.clone();
        assert!(t.jump(&old[0]).is_none());
        assert_eq!(t, before);
    }

    #[test]
    fn settings_between_two_pages_goes_back_and_forward() {
        let mut t = start();
        t.open_web("a", "A");
        t.moved(0, 1);
        t.set_page("b", "B");
        t.moved(1, 2);
        t.open_internal("solene://settings", "Settings");
        assert!(!t.shows_web() && t.can_go_back() && !t.can_go_forward());
        // The page was never closed, so nothing has to load.
        assert_eq!(url(t.back()), ("b".into(), 0));
        assert!(t.can_go_forward());
        assert_eq!(url(t.back()), ("b".into(), -1));
        t.moved(0, 2);
        t.set_page("a", "A");
        assert_eq!(url(t.back()).0, "solene://newtab");
        assert!(!t.can_go_back());
        assert_eq!(url(t.forward()), ("a".into(), 0));
        assert_eq!(url(t.forward()), ("a".into(), 1));
        t.moved(1, 2);
        assert_eq!(url(t.forward()).0, "solene://settings");
        assert!(!t.can_go_forward() && t.forward().is_none());
    }

    #[test]
    fn a_page_opened_from_settings_steps_over_it() {
        let mut t = start();
        t.open_web("a", "A");
        t.moved(0, 1);
        t.open_internal("solene://history", "History");
        t.open_web("b", "B");
        t.moved(1, 2);
        assert_eq!(url(t.back()).0, "solene://history");
        assert_eq!(url(t.back()), ("a".into(), -1));
        t.moved(0, 2);
        // Forward from a reaches History, not the engine's next entry.
        assert_eq!(url(t.forward()).0, "solene://history");
        assert_eq!(url(t.forward()), ("b".into(), 1));
    }

    #[test]
    fn following_a_link_after_going_back_drops_what_was_ahead() {
        let mut t = start();
        t.open_web("a", "A");
        t.moved(0, 1);
        t.open_internal("solene://settings", "Settings");
        t.back();
        assert!(t.can_go_forward());
        t.moved(1, 2);
        assert!(!t.can_go_forward());
        assert_eq!(url(t.back()).1, -1);
    }

    #[test]
    fn a_page_that_walks_its_own_history_keeps_the_trail_right() {
        let mut t = start();
        t.open_web("a", "A");
        t.moved(0, 1);
        t.open_internal("solene://history", "History");
        t.open_web("b", "B");
        t.moved(1, 2);
        t.moved(0, 2);
        assert_eq!(url(t.forward()).0, "solene://history");
    }

    #[test]
    fn a_hidden_page_that_moves_is_still_where_back_leads() {
        let mut t = start();
        t.open_web("a", "A");
        t.moved(0, 1);
        t.open_internal("solene://settings", "Settings");
        t.moved(1, 2);
        t.set_page("a2", "A2");
        assert_eq!(url(t.back()), ("a2".into(), 0));
        assert_eq!(url(t.back()).1, -1);
    }

    #[test]
    fn opening_the_same_internal_page_twice_adds_nothing() {
        let mut t = start();
        t.open_internal("solene://settings", "Settings");
        t.open_internal("solene://settings", "Settings");
        assert_eq!(url(t.back()).0, "solene://newtab");
        assert!(!t.can_go_back());
    }
}
