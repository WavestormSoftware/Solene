use super::*;
use crate::Store;
use crate::test_dir::TestDir;
use std::time::Instant;

const DAY: i64 = 86_400_000;

fn urls(pages: &[HistoryPage]) -> Vec<&str> {
    pages.iter().map(|page| &*page.url).collect()
}

#[test]
fn search_matches_word_starts_and_puts_hosts_first() {
    let store = Store::in_memory();
    let history = store.history();
    assert!(history.is_empty());
    for _ in 0..3 {
        history.record_visit("https://news.org/rust", "All about Git", Transition::Typed);
    }
    history.record_visit("https://www.github.com/a/B", "Projects", Transition::Link);
    history.record_visit(
        "https://x.org/caf%C3%A9?q=secret",
        "Über uns",
        Transition::Link,
    );

    let find = |query: &str| history.search(query, 9).len();
    assert_eq!(
        urls(&history.search("git", 9)),
        ["https://www.github.com/a/B", "https://news.org/rust"]
    );
    assert_eq!(history.search("git", 1).len(), 1);
    assert_eq!(find("hub"), 0, "only the start of a word matches");
    assert_eq!(find("g ab"), 1);
    assert_eq!(find("git projects"), 1);
    assert_eq!(find("https://www.github.com/a/b"), 1);
    assert_eq!(find("github.com/a/z"), 0);
    assert_eq!(find("CAFÉ üb"), 1);
    assert_eq!(find("secret"), 0, "query strings are not searched");
    assert_eq!(find("?!"), 0);
    assert_eq!(find(""), 3);
}

#[test]
fn typed_and_recent_visits_rank_higher() {
    let store = Store::in_memory();
    let history = store.history();
    assert!(history.is_empty());
    let now = now();
    for hour in 0..3 {
        history.record_at("https://a.org/link", "page", Transition::Link, now - hour);
    }
    history.record_at("https://b.org/typed", "page", Transition::Typed, now);
    for hour in 0..20 {
        history.record_at(
            "https://c.org/old",
            "page",
            Transition::Typed,
            now - 300 * DAY - hour,
        );
    }
    assert_eq!(
        urls(&history.search("page", 9)),
        [
            "https://b.org/typed",
            "https://a.org/link",
            "https://c.org/old"
        ]
    );
    let top = history.top_sites(2);
    assert_eq!(top[0].host, "b.org");
    assert_eq!((top[1].visits, top.len()), (3, 2));
    assert!((top[0].frecency - 4.0).abs() < 0.01, "{}", top[0].frecency);
}

#[test]
fn a_new_title_replaces_the_old_words() {
    let store = Store::in_memory();
    let history = store.history();
    history.record_visit("https://a.org/", "", Transition::Link);
    history.set_title("https://a.org/", "First words");
    history.set_title("https://a.org/", "Second");
    assert!(!history.is_empty());
    assert!(history.search("words", 9).is_empty());
    assert_eq!(history.search("sec", 9).len(), 1);
}

#[test]
fn days_page_without_losing_or_repeating_visits() {
    let store = Store::in_memory();
    let history = store.history();
    let start = 1_767_000_000_000;
    for i in 0..60 {
        // Pairs share a time, which must not split them over two pages.
        let url = format!("https://a.org/{i}");
        history.record_at(&url, "t", Transition::Link, start + i / 2 * DAY / 5);
    }
    let mut before = None;
    let mut seen = Vec::new();
    loop {
        let page = history.days("", before, 7);
        for day in &page.days {
            for visit in &day.visits {
                assert_eq!(history.calendar.day(visit.time).date, day.date);
                seen.push(visit.clone());
            }
        }
        before = page.next;
        if before.is_none() {
            break;
        }
    }
    assert_eq!(seen.len(), 60);
    assert!(seen.is_sorted_by(|a, b| a.time >= b.time));
    assert_eq!(history.days("17", None, 7).days[0].visits.len(), 1);
}

#[test]
fn deletes_reach_memory_and_disk_alike() {
    let dir = TestDir::new();
    let store = Store::open(&dir);
    let history = store.history();
    for i in 0..10 {
        let url = format!("https://www.a.org/{i}");
        history.record_at(&url, "a", Transition::Link, i * 10);
        history.record_at(&url, "a", Transition::Typed, i * 10 + 1000);
    }
    history.record_at("https://b.org/", "b", Transition::Link, 5000);
    history.record_at("https://c.org/", "c", Transition::Link, 6000);
    assert!(!history.is_empty());
    assert_eq!(history.visited_count("a.org"), 20);
    assert_eq!(history.delete_visit("https://www.a.org/3", 30), 1);
    assert_eq!(history.delete_url("https://www.a.org/4"), 2);
    assert_eq!(history.delete_range(0, 50), 3);
    assert_eq!(history.delete_host("b.org"), 1);
    assert_eq!(history.delete_host("b.org"), 0);
    assert_eq!(history.count_since(1000), 10);

    let state = |store: &Store| {
        let days = store.history().days("", None, 1000);
        (days, store.history().search("", 100).len())
    };
    let expected = state(&store);
    assert_eq!((expected.1, history.visited_count("www.a.org")), (10, 14));
    drop(store);
    let store = Store::open(&dir);
    assert_eq!(state(&store), expected);
    assert_eq!(store.history().delete_all(), 15);
    drop(store);
    assert!(Store::open(&dir).history().is_empty());
}

#[test]
fn removing_many_pages_keeps_the_rest_searchable() {
    let store = Store::in_memory();
    let visits = |range: std::ops::Range<i64>| {
        let visit = |i| ImportedVisit {
            url: format!("https://h{}.org/p{i}", i % 7),
            title: format!("title{i}"),
            time: i,
            transition: Transition::Link,
        };
        range.map(visit).collect::<Vec<_>>()
    };
    let history = store.history();
    assert_eq!(history.import(visits(0..2000)), 2000);
    assert_eq!(history.import(visits(1500..2100)), 100);
    assert_eq!(history.delete_range(0, 1900), 1900);
    assert_eq!(history.search("title", 5000).len(), 200);
    assert_eq!(history.search("title1950", 9).len(), 1);
    assert!(history.search("title5", 9).is_empty());
    assert_eq!(history.delete_range(1900, 1910), 10);
    assert_eq!(history.search("t", 5000).len(), 190);
}

#[test]
fn changes_made_while_loading_are_kept() {
    let dir = TestDir::new();
    let first = Store::open(&dir);
    for i in 0..3000 {
        let url = format!("https://a.org/{i}");
        first.history().record_at(&url, "old", Transition::Link, i);
    }
    drop(first);
    let store = Store::open(&dir);
    store
        .history()
        .record_visit("https://a.org/1", "new", Transition::Typed);
    assert_eq!(store.history().len(), 3000);
    let page = store.history().page("https://a.org/1").unwrap();
    assert_eq!((page.visits, page.typed, &*page.title), (2, 1, "new"));
}

#[test]
#[ignore = "benchmark; run with --release -- --ignored --nocapture"]
fn bench_100k_pages() {
    let dir = TestDir::new();
    let store = Store::open(&dir);
    let words = [
        "rust", "browser", "wiki", "news", "computer", "company", "weather", "garden", "music",
        "hiking", "how", "to", "the", "best", "of", "2026", "review", "guide", "forum", "photo",
    ];
    let word = |i: i64| words[(i.unsigned_abs() as usize * 7919 / 13) % words.len()];
    let visit = |i: i64| ImportedVisit {
        url: format!(
            "https://www.{}{}.com/{}/{}-{i}?id={i}",
            word(i),
            i % 5000,
            word(i / 3),
            word(i / 7)
        ),
        title: format!(
            "{} {} {} {i} - {}",
            word(i),
            word(i + 5),
            word(i / 11),
            word(i / 2)
        ),
        time: now() - i * 60_000,
        transition: if i % 9 == 0 {
            Transition::Typed
        } else {
            Transition::Link
        },
    };
    let timed = |name: &str, runs: u32, work: &mut dyn FnMut()| {
        let start = Instant::now();
        for _ in 0..runs {
            work();
        }
        println!(
            "{name:<28}{:>10.3} ms",
            start.elapsed().as_secs_f64() * 1000.0 / f64::from(runs)
        );
    };
    timed("import 100k", 1, &mut || {
        assert_eq!(
            store.history().import((0..100_000).map(visit).collect()),
            100_000
        );
    });
    timed("flush after import", 1, &mut || store.flush());
    drop(store);
    let mut opened = None;
    timed("open", 1, &mut || opened = Some(Store::open(&dir)));
    let store = opened.unwrap();
    let history = store.history();
    timed("history ready after open", 1, &mut || {
        assert_eq!(history.len(), 100_000)
    });
    for query in [
        "",
        "c",
        "co",
        "com",
        "comp",
        "rust gui",
        "w c t",
        "rust12.com/b",
        "zzz",
        "9",
    ] {
        timed(&format!("search {query:?}"), 200, &mut || {
            history.search(query, 10);
        });
    }
    let mut count = 0;
    timed("record_visit", 1000, &mut || {
        count += 1;
        history.record_visit(
            &format!("https://new.org/{count}"),
            "New page",
            Transition::Link,
        );
    });
    timed("top_sites(12)", 50, &mut || {
        history.top_sites(12);
    });
    timed("days page of 100", 50, &mut || {
        history.days("", None, 100);
    });
    timed("days filtered", 50, &mut || {
        history.days("garden", None, 100);
    });
    timed("visited_count", 200, &mut || {
        history.visited_count("rust0.com");
    });
    timed("delete_url", 1, &mut || {
        history.delete_url("https://new.org/5");
    });
    timed("delete_host", 1, &mut || {
        history.delete_host("new.org");
    });
    timed("delete half", 1, &mut || {
        history.delete_range(0, now() - 50_000 * 60_000);
    });
}
