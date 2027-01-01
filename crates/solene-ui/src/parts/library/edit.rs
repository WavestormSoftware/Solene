//! The dialog for one bookmark or folder.

use rune::{El, Key, KeyEvent, TextEdit, Tx, col};
use solene_services::extension_url;
use solene_store::{BookmarkNode, ROOT_FOLDER};

use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, MEDIUM, Tone, size, sp};

#[derive(Default)]
pub(super) struct Form {
    open: bool,
    /// `None` makes a new folder.
    id: Option<i64>,
    is_folder: bool,
    parent: i64,
    title: TextEdit,
    url: TextEdit,
}

fn all_of(text: String) -> TextEdit {
    let mut edit = TextEdit::new(text);
    let end = edit.text.len();
    edit.set_selection(0, end);
    edit
}

pub(super) fn open(s: &mut State, id: i64, tx: &mut Tx) {
    let Some(mark) = s.store.bookmarks().get(id) else {
        return;
    };
    s.parts.library.form = Form {
        open: true,
        id: Some(id),
        is_folder: mark.is_folder(),
        parent: mark.parent,
        title: all_of(mark.title),
        url: TextEdit::new(extension_url::shown(&mark.url.unwrap_or_default()).into_owned()),
    };
    tx.focus("bookmark-name", true);
    tx.motion(s.motion().standard());
}

pub(super) fn new_folder(s: &mut State, parent: i64, tx: &mut Tx) {
    s.parts.library.form = Form {
        open: true,
        is_folder: true,
        parent,
        title: all_of("New folder".into()),
        ..Form::default()
    };
    tx.focus("bookmark-name", true);
    tx.motion(s.motion().standard());
}

/// What somebody typed as an address, if it is one a bookmark may have.
fn address(typed: &str) -> Option<String> {
    let typed = extension_url::inner(typed.trim());
    if typed.is_empty() || typed.contains(char::is_whitespace) {
        return None;
    }
    match typed.split_once(':') {
        Some((scheme, rest)) if !rest.is_empty() && !scheme.contains('.') => {
            let known = [
                "http",
                "https",
                "file",
                "solene",
                "about",
                "ftp",
                "moz-extension",
            ];
            let port = scheme == "localhost";
            if port {
                return Some(format!("http://{typed}"));
            }
            known
                .contains(&scheme.to_ascii_lowercase().as_str())
                .then(|| typed.to_string())
        }
        _ => Some(format!("https://{typed}")),
    }
}

fn close(s: &mut State, tx: &mut Tx) {
    s.close_popover(tx);
    s.parts.library.form.open = false;
    tx.motion(s.motion().standard());
}

fn save(s: &mut State, tx: &mut Tx) {
    let form = &s.parts.library.form;
    let title = form.title.text.trim().to_string();
    let url = address(&form.url.text);
    if title.is_empty() || (!form.is_folder && url.is_none()) {
        return;
    }
    let marks = s.store.bookmarks();
    match form.id {
        Some(id) => {
            marks.edit(id, &title, url.as_deref().filter(|_| !form.is_folder));
            if marks.get(id).is_some_and(|mark| mark.parent != form.parent) {
                marks.move_to(id, form.parent, usize::MAX);
            }
        }
        None => {
            marks.add_folder(form.parent, Some(0), &title);
        }
    }
    close(s, tx);
}

/// Every folder it can go into: not itself, nor what lies inside it.
fn folders(nodes: &[BookmarkNode], not: Option<i64>, deep: usize, all: &mut Vec<(String, String)>) {
    for node in nodes {
        if !node.bookmark.is_folder() || Some(node.bookmark.id) == not {
            continue;
        }
        let name = format!("{}{}", "\u{2003}".repeat(deep), node.bookmark.title);
        all.push((node.bookmark.id.to_string(), name));
        folders(&node.children, not, deep + 1, all);
    }
}

pub(super) fn dialog(s: &State, t: &ThemeTokens) -> Option<El> {
    let form = &s.parts.library.form;
    if !form.open {
        return None;
    }
    let keys = |s: &mut State, event: &KeyEvent, tx: &mut Tx| {
        let enter = event.key == Key::Enter;
        if enter {
            save(s, tx);
        }
        enter
    };
    let named = |name: &str, control: El| {
        col()
            .w_full()
            .gap(sp(t, 6.0))
            .child(ui::words(t, name, size::SMALL, MEDIUM, t.text_secondary).a11y_hidden())
            .child(control)
    };
    let mut body = col().w_full().gap(sp(t, 14.0)).child(named(
        "Name",
        Field::new("bookmark-name", "Name", &form.title).build(
            t,
            |s| &mut s.parts.library.form.title,
            |_, _| {},
            keys,
        ),
    ));
    let url = address(&form.url.text);
    if !form.is_folder {
        let wrong = !form.url.text.trim().is_empty() && url.is_none();
        body = body.child(named(
            "Address",
            Field::new("bookmark-address", "Address", &form.url)
                .error(wrong.then_some("This is no address of a page"))
                .build(t, |s| &mut s.parts.library.form.url, |_, _| {}, keys),
        ));
    }
    let mut places = vec![(ROOT_FOLDER.to_string(), "All bookmarks".to_string())];
    let moved = form.id.filter(|_| form.is_folder);
    folders(&s.store.bookmarks().tree(), moved, 1, &mut places);
    let open = s.popover.as_deref() == Some("bookmark-folder");
    let place = ui::select(
        t,
        "bookmark-folder",
        "Folder",
        places,
        &form.parent.to_string(),
        open,
        |s, id, _| {
            if let Ok(id) = id.parse() {
                s.parts.library.form.parent = id;
            }
        },
    );
    body = body.child(named("Folder", rune::row().child(place)));
    let title = match (form.id, form.is_folder) {
        (None, _) => "New folder",
        (_, true) => "Edit folder",
        _ => "Edit bookmark",
    };
    let ready = !form.title.text.trim().is_empty() && (form.is_folder || url.is_some());
    let cancel = ui::button(t, "bookmark-cancel", "Cancel", Tone::Quiet, close);
    let keep = ui::button_if(t, "bookmark-save", "Save", Tone::Primary, ready, save);
    Some(ui::dialog(
        t,
        "bookmark-edit",
        title,
        400.0,
        body,
        [cancel, keep],
        close,
    ))
}

pub(super) fn scene(s: &mut State) {
    let found = s.store.bookmarks().search("ferry", 1);
    if let Some(mark) = found.first() {
        open(s, mark.id, &mut Tx::default());
    }
}

#[cfg(test)]
pub(super) fn form_named(s: &State, title: &str) -> Form {
    let form = &s.parts.library.form;
    Form {
        open: form.open,
        id: form.id,
        is_folder: form.is_folder,
        parent: form.parent,
        title: TextEdit::new(title.to_string()),
        url: TextEdit::new(form.url.text.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::address;

    #[test]
    fn only_addresses_of_pages_are_kept() {
        assert_eq!(
            address("example.org/a").as_deref(),
            Some("https://example.org/a")
        );
        assert_eq!(
            address("example.org:81/a").as_deref(),
            Some("https://example.org:81/a")
        );
        assert_eq!(
            address("localhost:3000").as_deref(),
            Some("http://localhost:3000")
        );
        assert_eq!(
            address("http://a.example").as_deref(),
            Some("http://a.example")
        );
        for bad in ["", "two words", "javascript:alert(1)", "data:text/html,x"] {
            assert_eq!(address(bad), None, "{bad}");
        }
    }
}
