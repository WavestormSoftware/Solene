use super::*;
use crate::test_dir::TestDir;
use crate::{BookmarkNode, ROOT_FOLDER as ROOT, Transition};

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Titles with their depth, as in `Bar/Folder/Page`.
fn outline(nodes: &[BookmarkNode], prefix: &str, out: &mut Vec<String>) {
    for node in nodes {
        let path = format!("{prefix}/{}", node.bookmark.title);
        out.push(path.clone());
        outline(&node.children, &path, out);
    }
}

fn outline_of(store: &Store) -> Vec<String> {
    let mut out = Vec::new();
    outline(&store.bookmarks().tree(), "", &mut out);
    out
}

fn firefox_fixture(dir: &Path) -> Connection {
    std::fs::create_dir_all(dir).unwrap();
    let conn = Connection::open(dir.join("places.sqlite")).unwrap();
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url LONGVARCHAR, title LONGVARCHAR,
             hidden INTEGER DEFAULT 0 NOT NULL);
         CREATE TABLE moz_historyvisits (id INTEGER PRIMARY KEY, from_visit INTEGER,
             place_id INTEGER, visit_date INTEGER, visit_type INTEGER);
         CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER,
             parent INTEGER, position INTEGER, title LONGVARCHAR, dateAdded INTEGER, guid TEXT);
         INSERT INTO moz_places (id, url, title) VALUES
             (1, 'https://a.org/', 'A'), (2, 'https://b.org/', NULL),
             (3, 'place:sort=8', 'Recent'), (4, 'https://ads.org/frame', 'Frame');
         INSERT INTO moz_historyvisits (place_id, visit_date, visit_type) VALUES
             (1, 1700000000000000, 2), (1, 1700000001000000, 1), (2, 1700000002000000, 6),
             (4, 1700000003000000, 8), (4, 1700000003000000, 4);
         INSERT INTO moz_bookmarks (id, type, fk, parent, position, title, dateAdded, guid) VALUES
             (1, 2, NULL, 0, 0, '', 0, 'root________'),
             (2, 2, NULL, 1, 0, 'menu', 0, 'menu________'),
             (3, 2, NULL, 1, 1, 'toolbar', 0, 'toolbar_____'),
             (4, 2, NULL, 1, 2, 'tags', 0, 'tags________'),
             (5, 2, NULL, 3, 1, 'Folder', 0, 'aaaaaaaaaaaa'),
             (6, 1, 1, 5, 0, 'In folder', 1700000000000000, 'bbbbbbbbbbbb'),
             (7, 1, 2, 3, 0, 'First', 0, 'cccccccccccc'),
             (8, 1, 3, 2, 0, 'Smart', 0, 'dddddddddddd'),
             (9, 3, NULL, 2, 1, NULL, 0, 'eeeeeeeeeeee'),
             (10, 2, NULL, 4, 0, 'a tag', 0, 'ffffffffffff'),
             (11, 1, 1, 10, 0, NULL, 0, 'gggggggggggg');",
    )
    .unwrap();
    conn
}

#[test]
fn firefox_is_read_while_it_runs() {
    let home = TestDir::new();
    let base = home.join(".mozilla/firefox");
    let ini = "[Install4F96]\nDefault=x.default\n\n[Profile1]\nName=Work\nIsRelative=1\n\
               Path=x.work\n\n[Profile0]\nName=gone\nPath=missing\n";
    write(&base.join("profiles.ini"), ini);
    let running = firefox_fixture(&base.join("x.work"));
    running
        .execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE;")
        .unwrap();

    let profiles = detect(&home);
    assert_eq!(profiles.len(), 1);
    assert_eq!(
        (&*profiles[0].browser, &*profiles[0].name),
        ("Firefox", "Work")
    );
    let store = Store::in_memory();
    let report = store.import_profile(&profiles[0], true, true).unwrap();
    assert_eq!((report.bookmarks, report.visits), (2, 3));
    assert_eq!(
        outline_of(&store),
        [
            "/Firefox",
            "/Firefox/Bookmarks Toolbar",
            "/Firefox/Bookmarks Toolbar/First",
            "/Firefox/Bookmarks Toolbar/Folder",
            "/Firefox/Bookmarks Toolbar/Folder/In folder",
        ]
    );
    let page = store.history().page("https://a.org/").unwrap();
    assert_eq!((page.visits, page.typed), (2, 1));
    assert_eq!(page.last_visit, 1_700_000_001_000);

    let again = store.import_profile(&profiles[0], true, true).unwrap();
    assert_eq!(again, ImportReport::default());
    assert_eq!(store.bookmarks().children(ROOT).len(), 1);
}

fn chromium_fixture(dir: &Path) {
    write(
        &dir.join("Bookmarks"),
        r#"{"roots": {
            "bookmark_bar": {"type": "folder", "name": "Bar", "children": [
                {"type": "url", "name": "One", "url": "https://one.org/", "date_added": "13344473600000000"},
                {"type": "folder", "name": "Sub", "children": [
                    {"type": "url", "name": "Two", "url": "https://two.org/"}]}]},
            "other": {"type": "folder", "name": "Other", "children": []}},
            "version": 1}"#,
    );
    let conn = Connection::open(dir.join("History")).unwrap();
    conn.execute_batch(
        "CREATE TABLE urls (id INTEGER PRIMARY KEY AUTOINCREMENT, url LONGVARCHAR,
             title LONGVARCHAR, visit_count INTEGER DEFAULT 0 NOT NULL);
         CREATE TABLE visits (id INTEGER PRIMARY KEY AUTOINCREMENT, url INTEGER NOT NULL,
             visit_time INTEGER NOT NULL, from_visit INTEGER, transition INTEGER DEFAULT 0 NOT NULL);
         INSERT INTO urls (id, url, title) VALUES (1, 'https://one.org/', 'One'),
             (2, 'https://redirect.org/', '');
         INSERT INTO visits (url, visit_time, transition) VALUES
             (1, 13344473600000000, 0x32000001), (1, 13344473601000000, 0x20000000 - 0x80000000),
             (2, 13344473600000000, 0x10000001), (1, 13344473602000000, 0x30000003);",
    )
    .unwrap();
}

#[test]
fn chromium_profiles_are_found_and_read() {
    let home = TestDir::new();
    let brave = home.join(".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser");
    write(
        &brave.join("Local State"),
        r#"{"profile": {"info_cache": {"Profile 1": {"name": "Home"}}}}"#,
    );
    chromium_fixture(&brave.join("Profile 1"));
    chromium_fixture(&home.join("snap/chromium/common/chromium/Default"));
    write(&home.join(".config/chromium/Default/Preferences"), "{}");

    let profiles = detect(&home);
    let names: Vec<_> = profiles.iter().map(|p| (&*p.browser, &*p.name)).collect();
    assert_eq!(names, [("Chromium", "Default"), ("Brave", "Home")]);
    let store = Store::in_memory();
    let report = store.import_profile(&profiles[1], true, true).unwrap();
    assert_eq!((report.bookmarks, report.visits), (2, 2));
    assert_eq!(
        outline_of(&store)[2..],
        [
            "/Brave/Bookmarks Bar/One",
            "/Brave/Bookmarks Bar/Sub",
            "/Brave/Bookmarks Bar/Sub/Two"
        ]
    );
    let added = store.bookmarks().find("https://one.org/").unwrap().added;
    assert_eq!(added, 1_700_000_000_000);
    let days = store.history().days("", None, 9).days;
    let visits: Vec<_> = days.iter().flat_map(|day| &day.visits).collect();
    assert_eq!(visits[1].time, 1_700_000_000_000);
    assert_eq!(visits[1].transition, Transition::Typed);
    assert_eq!(visits[0].transition, Transition::Link);
}

#[test]
fn a_new_profile_has_nothing_yet() {
    let dir = TestDir::new();
    let profile = BrowserProfile {
        browser: "Chromium".into(),
        name: "Default".into(),
        kind: BrowserKind::Chromium,
        path: dir.to_path_buf(),
    };
    let report = Store::in_memory()
        .import_profile(&profile, true, true)
        .unwrap();
    assert_eq!((report.bookmarks, report.visits), (0, 0));
}

#[test]
fn damaged_files_give_an_error() {
    let dir = TestDir::new();
    write(&dir.join("Bookmarks"), "[]");
    write(&dir.join("places.sqlite"), "nothing");
    let mut profile = BrowserProfile {
        kind: BrowserKind::Chromium,
        browser: "X".into(),
        name: "x".into(),
        path: dir.to_path_buf(),
    };
    assert!(profile.read_bookmarks().is_err());
    assert!(profile.read_history().is_err());
    profile.kind = BrowserKind::Firefox;
    assert!(profile.read_bookmarks().is_err());
}
