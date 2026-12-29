//! In-memory history: every page and visit, with a word index for search.
//!
//! Pages live in numbered slots. Each posting list holds the sorted slots of
//! the pages that contain a word, so a query is a union and an intersection of
//! bit sets and never touches the page text.

use super::Transition;
use crate::address::{host_of, path_of, rest_of, site_key};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Bound;
use std::sync::Arc;

/// A visit is worth half as much after this time.
const HALF_LIFE_MS: f64 = 30.0 * 86_400_000.0;
const MAX_WORD_CHARS: usize = 32;
const MAX_WORDS: usize = 48;
/// Above this many removed pages one pass over all lists is faster than
/// finding each page in its own lists.
const EDIT_LISTS_UP_TO: usize = 100;

type Slot = u32;

#[derive(Debug, Clone)]
pub(super) struct Page {
    pub url: Arc<str>,
    pub title: Arc<str>,
    pub visits: u32,
    pub typed: u32,
    pub last_visit: i64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Visit {
    pub time: i64,
    pub slot: Slot,
    pub kind: Transition,
}

#[derive(Debug, Clone)]
pub(super) struct NewVisit {
    pub url: Arc<str>,
    pub title: Arc<str>,
    pub time: i64,
    pub kind: Transition,
}

#[derive(Default)]
pub(super) struct Index {
    pages: Vec<Option<Page>>,
    /// Logarithm of the frecency score, see [`add_score`]. Kept apart from the
    /// pages so that ranking a large result stays in the cache.
    ranks: Vec<f64>,
    free: Vec<Slot>,
    by_url: HashMap<Arc<str>, Slot>,
    words: BTreeMap<Box<str>, Vec<Slot>>,
    /// The same lists for the first one and two characters of each word. They
    /// answer the first key presses, which match thousands of words.
    starts: HashMap<(char, Option<char>), Vec<Slot>>,
    hosts: BTreeMap<Box<str>, Vec<Slot>>,
    /// Sorted by time, then slot.
    visits: Vec<Visit>,
}

/// Add a visit to a score. Scores decay by half every [`HALF_LIFE_MS`]. Kept
/// as a logarithm relative to the epoch, the order of two scores never changes
/// with time, so nothing has to be recomputed as the clock moves on.
fn add_score(rank: f64, time: i64, kind: Transition) -> f64 {
    let visit = kind.weight().log2() + time as f64 / HALF_LIFE_MS;
    let (low, high) = if rank < visit {
        (rank, visit)
    } else {
        (visit, rank)
    };
    high + (low - high).exp2().ln_1p() / std::f64::consts::LN_2
}

/// Decode `%XX`; anything that is not valid UTF-8 afterwards becomes a gap.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |index: usize| {
            bytes
                .get(index)
                .and_then(|byte| char::from(*byte).to_digit(16))
        };
        if bytes[at] == b'%'
            && let (Some(high), Some(low)) = (hex(at + 1), hex(at + 2))
        {
            out.push((high * 16 + low) as u8);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// shortcut: scripts without spaces (Chinese, Japanese, Thai) form one long
// word, so only its start matches. Split them per character if users need it.
fn words_of(text: &str) -> impl Iterator<Item = String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| {
            let lower = word.chars().flat_map(char::to_lowercase);
            lower.take(MAX_WORD_CHARS).collect()
        })
}

fn page_words(url: &str, title: &str) -> BTreeSet<String> {
    let host = host_of(url).map(site_key).unwrap_or_default();
    words_of(&host)
        .chain(words_of(title))
        .chain(words_of(&percent_decode(path_of(url))))
        .take(MAX_WORDS)
        .collect()
}

fn start_keys(words: &BTreeSet<String>) -> BTreeSet<(char, Option<char>)> {
    let keys = words.iter().filter_map(|word| {
        let mut chars = word.chars();
        let first = chars.next()?;
        Some([(first, None), (first, chars.next())])
    });
    keys.flatten().collect()
}

fn insert_sorted(list: &mut Vec<Slot>, slot: Slot) {
    if list.last().is_none_or(|last| *last < slot) {
        list.push(slot);
    } else if let Err(at) = list.binary_search(&slot) {
        list.insert(at, slot);
    }
}

/// Remove `slot`; true when the list is now empty.
fn remove_sorted(list: &mut Vec<Slot>, slot: Slot) -> bool {
    if let Ok(at) = list.binary_search(&slot) {
        list.remove(at);
    }
    list.is_empty()
}

struct Bits(Vec<u64>);

impl Bits {
    fn empty(slots: usize) -> Self {
        Self(vec![0; slots.div_ceil(64)])
    }

    fn insert_all(&mut self, slots: &[Slot]) {
        for slot in slots {
            self.0[*slot as usize / 64] |= 1 << (slot % 64);
        }
    }

    fn contains(&self, slot: Slot) -> bool {
        self.0[slot as usize / 64] >> (slot % 64) & 1 == 1
    }

    fn intersect(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a &= b;
        }
    }

    fn unite(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a |= b;
        }
    }

    fn iter(&self) -> impl Iterator<Item = Slot> {
        self.0.iter().enumerate().flat_map(|(index, word)| {
            let mut left = *word;
            std::iter::from_fn(move || {
                let bit = (left != 0).then(|| left.trailing_zeros())?;
                left &= left - 1;
                Some(index as Slot * 64 + bit)
            })
        })
    }
}

/// Pages matching a query. Those in `first` start with the typed address.
struct Matches {
    all: Bits,
    first: Bits,
}

impl Index {
    pub fn page(&self, slot: Slot) -> Option<&Page> {
        self.pages.get(slot as usize)?.as_ref()
    }

    pub fn slot_of(&self, url: &str) -> Option<Slot> {
        self.by_url.get(url).copied()
    }

    pub fn visits(&self) -> &[Visit] {
        &self.visits
    }

    pub fn len(&self) -> usize {
        self.by_url.len()
    }

    /// Current frecency of a page: about one per recent visit by link.
    pub fn frecency(&self, slot: Slot, now: i64) -> f64 {
        (self.ranks[slot as usize] - now as f64 / HALF_LIFE_MS).exp2()
    }

    fn insert_page(&mut self, url: Arc<str>, title: Arc<str>) -> Slot {
        let page = Page {
            url: url.clone(),
            title,
            visits: 0,
            typed: 0,
            last_visit: i64::MIN,
        };
        let slot = self.free.pop().unwrap_or(self.pages.len() as Slot);
        if slot as usize == self.pages.len() {
            self.pages.push(None);
            self.ranks.push(f64::NEG_INFINITY);
        }
        self.ranks[slot as usize] = f64::NEG_INFINITY;
        self.add_words(slot, &page_words(&page.url, &page.title));
        if let Some(host) = host_of(&page.url) {
            let list = self.hosts.entry(site_key(host).into()).or_default();
            insert_sorted(list, slot);
        }
        self.pages[slot as usize] = Some(page);
        self.by_url.insert(url, slot);
        slot
    }

    fn remove_page(&mut self, slot: Slot) {
        let Some(page) = self.pages[slot as usize].take() else {
            return;
        };
        self.remove_words(slot, &page_words(&page.url, &page.title));
        if let Some(host) = host_of(&page.url).map(site_key)
            && let Some(list) = self.hosts.get_mut(host.as_str())
            && remove_sorted(list, slot)
        {
            self.hosts.remove(host.as_str());
        }
        self.by_url.remove(&page.url);
        self.free.push(slot);
    }

    fn add_words(&mut self, slot: Slot, words: &BTreeSet<String>) {
        for word in words {
            match self.words.get_mut(word.as_str()) {
                Some(list) => insert_sorted(list, slot),
                None => drop(self.words.insert(word.as_str().into(), vec![slot])),
            }
        }
        for key in start_keys(words) {
            insert_sorted(self.starts.entry(key).or_default(), slot);
        }
    }

    fn remove_words(&mut self, slot: Slot, words: &BTreeSet<String>) {
        for word in words {
            if let Some(list) = self.words.get_mut(word.as_str())
                && remove_sorted(list, slot)
            {
                self.words.remove(word.as_str());
            }
        }
        for key in start_keys(words) {
            if let Some(list) = self.starts.get_mut(&key)
                && remove_sorted(list, slot)
            {
                self.starts.remove(&key);
            }
        }
    }

    /// Returns false when the page is unknown or already has this title.
    pub fn set_title(&mut self, url: &str, title: &Arc<str>) -> bool {
        let Some(&slot) = self.by_url.get(url) else {
            return false;
        };
        let Some(page) = self.pages[slot as usize].as_mut() else {
            return false;
        };
        if page.title == *title {
            return false;
        }
        let old_title = std::mem::replace(&mut page.title, title.clone());
        let old = page_words(url, &old_title);
        let new = page_words(url, title);
        self.remove_words(slot, &old);
        self.add_words(slot, &new);
        true
    }

    /// Add visits, skipping any that are already known (same page and time).
    /// Returns the number added.
    pub fn add_visits(&mut self, new: &[NewVisit]) -> usize {
        let mut batch: Vec<Visit> = new
            .iter()
            .map(|visit| {
                let slot = match self.by_url.get(&visit.url) {
                    Some(slot) => *slot,
                    None => self.insert_page(visit.url.clone(), visit.title.clone()),
                };
                Visit {
                    time: visit.time,
                    slot,
                    kind: visit.kind,
                }
            })
            .collect();
        let key = |visit: &Visit| (visit.time, visit.slot);
        batch.sort_by_key(key);
        batch.dedup_by_key(|visit| key(visit));
        batch.retain(|visit| self.visits.binary_search_by_key(&key(visit), key).is_err());
        for visit in &batch {
            self.count_visit(*visit);
        }
        let in_order = match (self.visits.last(), batch.first()) {
            (Some(last), Some(first)) => key(last) < key(first),
            _ => true,
        };
        self.visits.extend_from_slice(&batch);
        if !in_order {
            self.visits.sort_by_key(key);
        }
        batch.len()
    }

    fn count_visit(&mut self, visit: Visit) {
        if let Some(page) = &mut self.pages[visit.slot as usize] {
            page.visits += 1;
            page.typed += u32::from(visit.kind == Transition::Typed);
            page.last_visit = page.last_visit.max(visit.time);
            let rank = &mut self.ranks[visit.slot as usize];
            *rank = add_score(*rank, visit.time, visit.kind);
        }
    }

    /// Remove the visits `gone` selects and the pages left without any.
    /// Returns the number of visits removed.
    pub fn remove_visits(&mut self, gone: impl Fn(&Visit) -> bool) -> usize {
        let before = self.visits.len();
        let mut touched = Bits::empty(self.pages.len());
        self.visits.retain(|visit| {
            let keep = !gone(visit);
            if !keep {
                touched.insert_all(&[visit.slot]);
            }
            keep
        });
        let removed = before - self.visits.len();
        if removed == 0 {
            return 0;
        }
        for slot in touched.iter() {
            if let Some(page) = &mut self.pages[slot as usize] {
                (page.visits, page.typed, page.last_visit) = (0, 0, i64::MIN);
                self.ranks[slot as usize] = f64::NEG_INFINITY;
            }
        }
        let visits = std::mem::take(&mut self.visits);
        for visit in visits.iter().filter(|visit| touched.contains(visit.slot)) {
            self.count_visit(*visit);
        }
        self.visits = visits;
        let unvisited = |slot: &Slot| self.page(*slot).is_some_and(|page| page.visits == 0);
        let empty: Vec<Slot> = touched.iter().filter(unvisited).collect();
        if empty.len() > EDIT_LISTS_UP_TO {
            self.remove_pages(&empty);
        } else {
            for slot in empty {
                self.remove_page(slot);
            }
        }
        removed
    }

    /// Remove many pages in one pass over all lists.
    fn remove_pages(&mut self, gone: &[Slot]) {
        let mut bits = Bits::empty(self.pages.len());
        bits.insert_all(gone);
        let keep = |list: &mut Vec<Slot>| {
            list.retain(|slot| !bits.contains(*slot));
            !list.is_empty()
        };
        self.words.retain(|_, list| keep(list));
        self.starts.retain(|_, list| keep(list));
        self.hosts.retain(|_, list| keep(list));
        for slot in gone {
            if let Some(page) = self.pages[*slot as usize].take() {
                self.by_url.remove(&page.url);
                self.free.push(*slot);
            }
        }
    }

    pub fn host_slots(&self, host: &str) -> &[Slot] {
        self.hosts
            .get(site_key(host).as_str())
            .map_or(&[], Vec::as_slice)
    }

    pub fn hosts(&self) -> impl Iterator<Item = (&str, &[Slot])> {
        self.hosts
            .iter()
            .map(|(host, slots)| (&**host, slots.as_slice()))
    }

    fn pages_with_word(&self, prefix: &str) -> Bits {
        let mut bits = Bits::empty(self.pages.len());
        let mut chars = prefix.chars();
        if let (Some(first), second, None) = (chars.next(), chars.next(), chars.next()) {
            if let Some(slots) = self.starts.get(&(first, second)) {
                bits.insert_all(slots);
            }
        } else {
            for slots in lists_starting_with(&self.words, prefix) {
                bits.insert_all(slots);
            }
        }
        bits
    }

    /// Pages whose address, without scheme and `www.`, starts with `typed`.
    fn pages_at_address(&self, typed: &str) -> Bits {
        let mut bits = Bits::empty(self.pages.len());
        let typed = typed.split_once("://").map_or(typed, |(_, rest)| rest);
        let typed = typed.strip_prefix("www.").unwrap_or(typed);
        if let Some((host, _)) = typed.split_once('/') {
            let path = &typed[host.len()..];
            for slot in self.host_slots(host) {
                let starts = self.page(*slot).is_some_and(|page| {
                    let start = rest_of(&page.url).as_bytes().get(..path.len());
                    start.is_some_and(|start| start.eq_ignore_ascii_case(path.as_bytes()))
                });
                if starts {
                    bits.insert_all(&[*slot]);
                }
            }
        } else if !typed.is_empty() {
            for slots in lists_starting_with(&self.hosts, typed) {
                bits.insert_all(slots);
            }
        }
        bits
    }

    fn matches(&self, query: &str) -> Matches {
        let query = query.trim().to_lowercase();
        let typed = query.split_whitespace().next().unwrap_or("");
        let mut first = self.pages_at_address(typed);
        let mut all: Option<Bits> = None;
        let text = query.split_once("://").map_or(&*query, |(_, rest)| rest);
        let text = text.strip_prefix("www.").unwrap_or(text);
        for word in words_of(text) {
            let pages = self.pages_with_word(&word);
            match &mut all {
                Some(all) => all.intersect(&pages),
                None => all = Some(pages),
            }
        }
        let mut all = all.unwrap_or_else(|| {
            let mut bits = Bits::empty(self.pages.len());
            if query.is_empty() {
                bits.insert_all(&self.by_url.values().copied().collect::<Vec<_>>());
            }
            bits
        });
        if typed.len() == query.len() {
            all.unite(&first);
        } else {
            first.intersect(&all);
        }
        Matches { all, first }
    }

    /// The best pages for a query: those whose address starts with it, then
    /// the others, each by frecency.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Slot> {
        let matches = self.matches(query);
        let mut best: Vec<(bool, f64, Slot)> = Vec::with_capacity(limit.min(1024) + 1);
        for slot in matches.all.iter() {
            let entry = (
                matches.first.contains(slot),
                self.ranks[slot as usize],
                slot,
            );
            let better = |other: &(bool, f64, Slot)| {
                (other.0, other.1).partial_cmp(&(entry.0, entry.1))
                    != Some(std::cmp::Ordering::Less)
            };
            if best.len() >= limit && best.last().is_none_or(better) {
                continue;
            }
            best.insert(best.partition_point(better), entry);
            best.truncate(limit);
        }
        best.into_iter().map(|(_, _, slot)| slot).collect()
    }

    /// Visits before `before`, newest first, on pages matching `query`.
    pub fn visits_before(&self, query: &str, before: i64) -> impl Iterator<Item = &Visit> {
        let filter = (!query.trim().is_empty()).then(|| self.matches(query).all);
        let end = self.visits.partition_point(|visit| visit.time < before);
        self.visits[..end]
            .iter()
            .rev()
            .filter(move |visit| filter.as_ref().is_none_or(|bits| bits.contains(visit.slot)))
    }
}

fn lists_starting_with<'a>(
    map: &'a BTreeMap<Box<str>, Vec<Slot>>,
    prefix: &'a str,
) -> impl Iterator<Item = &'a Vec<Slot>> {
    map.range::<str, _>((Bound::Included(prefix), Bound::Unbounded))
        .take_while(move |(key, _)| key.starts_with(prefix))
        .map(|(_, slots)| slots)
}
