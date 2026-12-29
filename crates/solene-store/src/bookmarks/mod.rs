//! Bookmarks and folders in manual order.

mod html;

use crate::Area;
use crate::db::{Db, lock, write_order};
use crate::time::{new_id, now};
use rusqlite::{Connection, Result, params};
use std::collections::HashMap;
use std::sync::Mutex;

/// The folder that holds everything. It always exists and has no entry.
pub const ROOT: i64 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookmark {
    pub id: i64,
    pub parent: i64,
    pub title: String,
    /// `None` for a folder.
    pub url: Option<String>,
    pub added: i64,
}

impl Bookmark {
    pub fn is_folder(&self) -> bool {
        self.url.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkNode {
    pub bookmark: Bookmark,
    pub children: Vec<BookmarkNode>,
}

/// A bookmark or folder to import.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedBookmark {
    pub title: String,
    /// `None` for a folder.
    pub url: Option<String>,
    /// Zero when unknown.
    pub added: i64,
    pub children: Vec<ImportedBookmark>,
}

#[derive(Default)]
struct Tree {
    nodes: HashMap<i64, Bookmark>,
    children: HashMap<i64, Vec<i64>>,
    /// Number of bookmarks per URL.
    urls: HashMap<String, u32>,
}

impl Tree {
    fn children(&self, folder: i64) -> &[i64] {
        self.children.get(&folder).map_or(&[], Vec::as_slice)
    }

    fn is_folder(&self, id: i64) -> bool {
        id == ROOT || self.nodes.get(&id).is_some_and(Bookmark::is_folder)
    }

    fn insert(&mut self, bookmark: Bookmark, index: usize) {
        let siblings = self.children.entry(bookmark.parent).or_default();
        siblings.insert(index.min(siblings.len()), bookmark.id);
        self.count_url(bookmark.url.as_deref(), true);
        self.nodes.insert(bookmark.id, bookmark);
    }

    fn count_url(&mut self, url: Option<&str>, add: bool) {
        let Some(url) = url else { return };
        if add {
            *self.urls.entry(url.to_owned()).or_default() += 1;
        } else if let Some(count) = self.urls.get_mut(url) {
            *count -= 1;
            if *count == 0 {
                self.urls.remove(url);
            }
        }
    }

    fn detach(&mut self, id: i64) {
        if let Some(siblings) = self
            .nodes
            .get(&id)
            .and_then(|node| self.children.get_mut(&node.parent))
        {
            siblings.retain(|sibling| *sibling != id);
        }
    }

    /// The entry and everything below it, parents first.
    fn subtree(&self, id: i64) -> Vec<i64> {
        let mut found = vec![id];
        let mut at = 0;
        while at < found.len() {
            found.extend_from_slice(self.children(found[at]));
            at += 1;
        }
        found
    }

    fn build(&self, folder: i64) -> Vec<BookmarkNode> {
        let children = self.children(folder).iter();
        children
            .filter_map(|id| {
                Some(BookmarkNode {
                    bookmark: self.nodes.get(id)?.clone(),
                    children: self.build(*id),
                })
            })
            .collect()
    }
}

pub struct Bookmarks {
    db: Db,
    tree: Mutex<Tree>,
}

impl Bookmarks {
    pub(crate) fn load(db: Db, conn: &Connection) -> Result<Self> {
        let mut query = conn
            .prepare("SELECT id, parent, title, url, added FROM bookmarks ORDER BY position, id")?;
        let rows = query.query_map([], |row| {
            Ok(Bookmark {
                id: row.get(0)?,
                parent: row.get(1)?,
                title: row.get(2)?,
                url: row.get(3)?,
                added: row.get(4)?,
            })
        })?;
        let mut tree = Tree::default();
        for bookmark in rows {
            tree.insert(bookmark?, usize::MAX);
        }
        Ok(Self {
            db,
            tree: Mutex::new(tree),
        })
    }

    /// Add a bookmark at `index` in a folder (`None` for the end). An unknown
    /// folder means [`ROOT`].
    pub fn add(&self, parent: i64, index: Option<usize>, title: &str, url: &str) -> i64 {
        self.insert(parent, index, title, Some(url.trim().to_owned()))
    }

    pub fn add_folder(&self, parent: i64, index: Option<usize>, title: &str) -> i64 {
        self.insert(parent, index, title, None)
    }

    fn insert(&self, parent: i64, index: Option<usize>, title: &str, url: Option<String>) -> i64 {
        let mut tree = lock(&self.tree);
        let bookmark = Bookmark {
            id: new_id(),
            parent: if tree.is_folder(parent) { parent } else { ROOT },
            title: title.trim().to_owned(),
            url,
            added: now(),
        };
        let (id, parent) = (bookmark.id, bookmark.parent);
        tree.insert(bookmark.clone(), index.unwrap_or(usize::MAX));
        let order = tree.children(parent).to_vec();
        self.db.write(Area::Bookmarks, move |conn| {
            insert_row(conn, &bookmark, 0)?;
            write_order(conn, "bookmarks", &order)
        });
        id
    }

    /// Change the title, and the URL when one is given. A folder has no URL.
    pub fn edit(&self, id: i64, title: &str, url: Option<&str>) -> bool {
        let mut tree = lock(&self.tree);
        let Some(node) = tree.nodes.get_mut(&id) else {
            return false;
        };
        node.title = title.trim().to_owned();
        if let (Some(new), Some(old)) = (url, node.url.as_mut()) {
            let old = std::mem::replace(old, new.trim().to_owned());
            let new = node.url.clone();
            tree.count_url(Some(&old), false);
            tree.count_url(new.as_deref(), true);
        }
        let node = tree.nodes[&id].clone();
        self.db.write(Area::Bookmarks, move |conn| {
            conn.execute(
                "UPDATE bookmarks SET title = ?2, url = ?3 WHERE id = ?1",
                params![node.id, node.title, node.url],
            )
            .map(drop)
        });
        true
    }

    /// Move an entry to `index` in a folder, counted without the entry itself.
    /// Refused when the target is no folder or lies inside the moved folder.
    pub fn move_to(&self, id: i64, parent: i64, index: usize) -> bool {
        let mut tree = lock(&self.tree);
        if !tree.nodes.contains_key(&id)
            || !tree.is_folder(parent)
            || tree.subtree(id).contains(&parent)
        {
            return false;
        }
        tree.detach(id);
        let siblings = tree.children.entry(parent).or_default();
        siblings.insert(index.min(siblings.len()), id);
        if let Some(node) = tree.nodes.get_mut(&id) {
            node.parent = parent;
        }
        let order = tree.children(parent).to_vec();
        self.db.write(Area::Bookmarks, move |conn| {
            conn.execute(
                "UPDATE bookmarks SET parent = ?2 WHERE id = ?1",
                params![id, parent],
            )?;
            write_order(conn, "bookmarks", &order)
        });
        true
    }

    /// Remove an entry with everything in it. Returns the number of entries.
    pub fn remove(&self, id: i64) -> usize {
        self.remove_from(&mut lock(&self.tree), id)
    }

    fn remove_from(&self, tree: &mut Tree, id: i64) -> usize {
        if !tree.nodes.contains_key(&id) {
            return 0;
        }
        tree.detach(id);
        let gone = tree.subtree(id);
        for id in &gone {
            tree.children.remove(id);
            if let Some(node) = tree.nodes.remove(id) {
                tree.count_url(node.url.as_deref(), false);
            }
        }
        let count = gone.len();
        self.db.write(Area::Bookmarks, move |conn| {
            let mut delete = conn.prepare_cached("DELETE FROM bookmarks WHERE id = ?1")?;
            gone.iter()
                .try_for_each(|id| delete.execute([id]).map(drop))
        });
        count
    }

    /// Remove every bookmark of a page, for the star in the address bar.
    pub fn remove_url(&self, url: &str) -> usize {
        let mut tree = lock(&self.tree);
        let nodes = tree.nodes.values();
        let ids: Vec<i64> = nodes
            .filter(|node| node.url.as_deref() == Some(url))
            .map(|node| node.id)
            .collect();
        ids.iter().map(|id| self.remove_from(&mut tree, *id)).sum()
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        lock(&self.tree).urls.contains_key(url)
    }

    pub fn get(&self, id: i64) -> Option<Bookmark> {
        lock(&self.tree).nodes.get(&id).cloned()
    }

    /// The oldest bookmark of a page.
    pub fn find(&self, url: &str) -> Option<Bookmark> {
        let tree = lock(&self.tree);
        let nodes = tree.nodes.values();
        nodes
            .filter(|node| node.url.as_deref() == Some(url))
            .min_by_key(|node| node.id)
            .cloned()
    }

    /// Entries directly in a folder.
    pub fn children(&self, folder: i64) -> Vec<Bookmark> {
        let tree = lock(&self.tree);
        let ids = tree.children(folder).iter();
        ids.filter_map(|id| tree.nodes.get(id).cloned()).collect()
    }

    pub fn tree(&self) -> Vec<BookmarkNode> {
        lock(&self.tree).build(ROOT)
    }

    /// Bookmarks whose title or URL contains every word of `query`; those
    /// whose title or address starts with it come first.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Bookmark> {
        let query = query.trim().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let tree = lock(&self.tree);
        let mut found: Vec<(u8, i64)> = tree
            .nodes
            .values()
            .filter_map(|node| {
                let url = node.url.as_ref()?.to_lowercase();
                let title = node.title.to_lowercase();
                if !words
                    .iter()
                    .all(|word| title.contains(word) || url.contains(word))
                {
                    return None;
                }
                let address = url.split_once("://").map_or(&*url, |(_, rest)| rest);
                let address = address.strip_prefix("www.").unwrap_or(address);
                let first = [&*url, &title, address]
                    .iter()
                    .any(|text| text.starts_with(&query));
                let rank = match (first, title.contains(&query)) {
                    (true, _) => 0,
                    (_, true) => 1,
                    _ => 2,
                };
                Some((rank, node.id))
            })
            .collect();
        found.sort_unstable();
        let ids = found.into_iter().take(limit);
        ids.filter_map(|(_, id)| tree.nodes.get(&id).cloned())
            .collect()
    }

    /// Add entries from another browser to a folder. Folders with the same
    /// name are merged and a URL already in the folder is skipped, so a second
    /// import adds nothing. Returns the number of new bookmarks.
    pub fn import(&self, parent: i64, entries: &[ImportedBookmark]) -> usize {
        let mut tree = lock(&self.tree);
        let parent = if tree.is_folder(parent) { parent } else { ROOT };
        let mut rows = Vec::new();
        let count = import_into(&mut tree, parent, entries, &mut rows);
        if !rows.is_empty() {
            self.db.write(Area::Bookmarks, move |conn| {
                rows.iter()
                    .try_for_each(|(row, position)| insert_row(conn, row, *position))
            });
        }
        count
    }

    /// Import a Netscape bookmark file, the export format of every browser.
    pub fn import_html(&self, parent: i64, html: &str) -> usize {
        self.import(parent, &html::parse(html))
    }

    /// Export everything as a Netscape bookmark file.
    pub fn export_html(&self) -> String {
        html::write(&self.tree())
    }
}

fn import_into(
    tree: &mut Tree,
    parent: i64,
    entries: &[ImportedBookmark],
    rows: &mut Vec<(Bookmark, usize)>,
) -> usize {
    // Index what the folder holds: a flat import can have thousands of entries.
    let mut folders = HashMap::new();
    let mut urls = std::collections::HashSet::new();
    for node in tree
        .children(parent)
        .iter()
        .filter_map(|id| tree.nodes.get(id))
    {
        match &node.url {
            Some(url) => drop(urls.insert(url.clone())),
            None => drop(folders.insert(node.title.clone(), node.id)),
        }
    }
    let mut count = 0;
    for entry in entries {
        let title = entry.title.trim();
        let url = entry.url.as_deref().map(str::trim);
        let known = match url {
            Some(url) if url.is_empty() || !urls.insert(url.to_owned()) => continue,
            Some(_) => None,
            None => folders.get(title).copied(),
        };
        let id = known.unwrap_or_else(|| {
            let bookmark = Bookmark {
                id: new_id(),
                parent,
                title: if title.is_empty() {
                    url.unwrap_or("")
                } else {
                    title
                }
                .to_owned(),
                url: url.map(str::to_owned),
                added: if entry.added > 0 { entry.added } else { now() },
            };
            rows.push((bookmark.clone(), tree.children(parent).len()));
            let id = bookmark.id;
            tree.insert(bookmark, usize::MAX);
            id
        });
        if url.is_some() {
            count += 1;
        } else {
            folders.insert(title.to_owned(), id);
            count += import_into(tree, id, &entry.children, rows);
        }
    }
    count
}

fn insert_row(conn: &Connection, bookmark: &Bookmark, position: usize) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO bookmarks (id, parent, position, title, url, added)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![
        bookmark.id,
        bookmark.parent,
        position as i64,
        bookmark.title,
        bookmark.url,
        bookmark.added
    ])
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Store;
    use crate::test_dir::TestDir;

    fn titles(entries: &[Bookmark]) -> Vec<&str> {
        entries.iter().map(|entry| &*entry.title).collect()
    }

    #[test]
    fn order_nesting_and_moves_survive_a_restart() {
        let dir = TestDir::new();
        let store = Store::open(&dir);
        let marks = store.bookmarks();
        let a = marks.add(ROOT, None, "a", "https://a/");
        let folder = marks.add_folder(ROOT, Some(0), "folder");
        let inner = marks.add_folder(folder, None, "inner");
        let b = marks.add(inner, None, "b", "https://b/");
        let c = marks.add(ROOT, Some(1), "c", "https://c/");
        assert_eq!(titles(&marks.children(ROOT)), ["folder", "c", "a"]);

        assert!(!marks.move_to(folder, inner, 0), "a folder into itself");
        assert!(!marks.move_to(a, b, 0), "into a bookmark");
        assert!(marks.move_to(a, ROOT, 0));
        assert!(marks.move_to(c, inner, 0));
        assert!(marks.edit(b, "B", Some("https://b2/")));
        assert!(!marks.is_bookmarked("https://b/") && marks.is_bookmarked("https://b2/"));

        let tree = marks.tree();
        drop(store);
        let store = Store::open(&dir);
        let marks = store.bookmarks();
        assert_eq!(marks.tree(), tree);
        assert_eq!(titles(&marks.children(ROOT)), ["a", "folder"]);
        assert_eq!(titles(&marks.children(inner)), ["c", "B"]);
        assert_eq!(marks.remove(folder), 4);
        assert!(!marks.is_bookmarked("https://c/"));
        drop(store);
        let store = Store::open(&dir);
        assert_eq!(titles(&store.bookmarks().search("", 9)), ["a"]);
    }

    #[test]
    fn the_same_page_can_be_in_two_folders() {
        let store = Store::in_memory();
        let marks = store.bookmarks();
        let folder = marks.add_folder(ROOT, None, "f");
        let first = marks.add(ROOT, None, "x", "https://x/");
        marks.add(folder, None, "x", "https://x/");
        marks.remove(first);
        assert!(marks.is_bookmarked("https://x/"));
        assert_eq!(marks.remove_url("https://x/"), 1);
        assert!(!marks.is_bookmarked("https://x/"));
    }

    #[test]
    fn search_ranks_starts_before_the_rest() {
        let store = Store::in_memory();
        let marks = store.bookmarks();
        marks.add(ROOT, None, "x", "https://x.org/rust");
        marks.add(ROOT, None, "The Rust book", "https://y.org/");
        marks.add(ROOT, None, "z", "https://www.rust-lang.org/");
        let found = marks.search("RUST", 9);
        assert_eq!(titles(&found), ["z", "The Rust book", "x"]);
        assert_eq!(marks.search("book y.org", 9).len(), 1);
    }
}
