//! The menu for what lies under the pointer.

use rune::{Align, El, Icon, Side, Tx};
use solene_engine::{
    ContextMenuAction, ContextMenuKind, ContextMenuRequested, EngineCommand, EngineEvent,
};
use solene_services::extension_url;
use solene_services::omnibox::clean_link;

use super::menu_extensions;
use crate::icons;
use solene_services::omnibox::search_engine;

use crate::shell::{Ask, Open, on};
use crate::state::{Notice, State, host_of_url, is_http_or_https, is_page_context_navigable};
use crate::theme::ThemeTokens;
use crate::ui::{Item, Menu};

const WIDTH: f32 = 288.0;

/// Text of a request, when there is any.
fn some(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub(super) fn event(s: &mut State, event: &EngineEvent) -> bool {
    match event {
        EngineEvent::ContextMenuRequested(request) => {
            s.menu = None;
            s.close_suggestions();
            s.parts.tools.menu = Some(request.clone());
            s.parts.tools.menu_group = None;
            s.parts.tools.moved = true;
            true
        }
        EngineEvent::LoadStarted { view_id, .. }
        | EngineEvent::Crashed { view_id, .. }
        | EngineEvent::ViewClosed { view_id } => {
            let menu = &mut s.parts.tools.menu;
            menu.take_if(|menu| menu.view_id == *view_id).is_some()
        }
        _ => false,
    }
}

pub(super) fn close(s: &mut State, tx: &mut Tx) {
    if s.parts.tools.menu.take().is_some() {
        tx.focus("page-surface", false);
        tx.motion(s.motion().quick());
    }
}

/// An entry with an icon that closes the menu before it does its work.
fn entry<'t>(
    menu: Menu<'t>,
    key: &str,
    name: impl Into<String>,
    icon: &'static Icon,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> Menu<'t> {
    entry_if(menu, true, key, name, icon, press)
}

fn entry_if<'t>(
    menu: Menu<'t>,
    enabled: bool,
    key: &str,
    name: impl Into<String>,
    icon: &'static Icon,
    press: impl Fn(&mut State, &mut Tx) + 'static,
) -> Menu<'t> {
    let item = Item::new(key, name).icon(icon).enabled(enabled);
    menu.item(item, move |s, tx| {
        close(s, tx);
        press(s, tx);
    })
}

/// An entry that runs a named action and shows its shortcut.
fn named<'t>(
    menu: Menu<'t>,
    s: &State,
    enabled: bool,
    key: &str,
    action: &'static str,
    icon: &'static Icon,
) -> Menu<'t> {
    let mut item = Item::action(s, action).icon(icon).enabled(enabled);
    item.key = key.to_string();
    menu.item(item, move |s, tx| {
        close(s, tx);
        crate::state::run_action(s, action, None, tx);
    })
}

fn copy<'t>(menu: Menu<'t>, key: &str, name: &str, icon: &'static Icon, text: String) -> Menu<'t> {
    let text = extension_url::shown(&text).into_owned();
    entry(menu, key, name, icon, move |_, tx| tx.copy(text.clone()))
}

fn download<'t>(
    menu: Menu<'t>,
    request: &ContextMenuRequested,
    key: &str,
    name: &str,
    url: &str,
    ask: bool,
) -> Menu<'t> {
    let (view, url) = (request.view_id, url.to_string());
    entry(menu, key, name, &icons::DOWNLOAD, move |s, _| {
        s.context_download(view, url.clone(), ask);
    })
}

fn engine<'t>(
    menu: Menu<'t>,
    request: &ContextMenuRequested,
    key: &str,
    name: &str,
    icon: &'static Icon,
    action: ContextMenuAction,
) -> Menu<'t> {
    let view_id = request.view_id;
    entry(menu, key, name, icon, move |s, _| {
        s.tell(|request_id| EngineCommand::ContextMenuAction {
            request_id,
            view_id,
            action,
        });
    })
}

fn link_entries<'t>(s: &State, mut menu: Menu<'t>, request: &ContextMenuRequested) -> Menu<'t> {
    let Some(link) = some(&request.link_url) else {
        return menu;
    };
    let url = link.to_string();
    if is_page_context_navigable(link) {
        let (tab, window) = (url.clone(), url.clone());
        menu = entry(
            menu,
            "ctx-open-link-new-tab",
            "Open link in new tab",
            &icons::PLUS,
            move |s, _| s.open_url_in_new_tab(&tab),
        );
        if !s.private_window {
            menu = entry(
                menu,
                "ctx-open-link-window",
                "Open link in new window",
                &icons::APP_WINDOW,
                move |s, tx| {
                    s.ask(Ask::Window(Open::Url(window.clone())));
                    tx.request_poll();
                },
            );
        }
    }
    if is_http_or_https(link) {
        let (private, mark) = (url.clone(), url.clone());
        menu = entry(
            menu,
            "ctx-open-link-private",
            "Open link in private window",
            &icons::VENETIAN_MASK,
            move |s, _| s.open_private_window_at(Some(&private)),
        );
        if let Some(tab) = s
            .tab_for_view(request.view_id)
            .filter(|tab| s.split_half(*tab).is_none())
        {
            let aside = url.clone();
            menu = entry(
                menu,
                "ctx-open-link-split",
                "Open link in split view",
                &icons::COLUMNS_2,
                move |s, tx| {
                    s.open_url_in_new_tab(&aside);
                    let Some(new) = s.browser.active_tab_id().filter(|new| *new != tab) else {
                        return;
                    };
                    s.split_with(tab, new);
                    s.sync_view_state();
                    tx.motion(s.motion().standard());
                },
            );
        }
        if !s.private_window && !s.store.bookmarks().is_bookmarked(link) {
            menu = entry(
                menu.line(),
                "ctx-bookmark-link",
                "Bookmark link",
                &icons::STAR,
                move |s, _| bookmark(s, &mark),
            );
        }
    }
    let clean = clean_link(link);
    let changed = clean != link;
    menu = if changed && s.config.on("privacy.clean_links") {
        let menu = copy(
            menu.line(),
            "ctx-copy-link",
            "Copy link",
            &icons::LINK,
            clean,
        );
        copy(
            menu,
            "ctx-copy-original-link",
            "Copy link with tracking",
            &icons::COPY,
            url.clone(),
        )
    } else {
        let menu = copy(
            menu.line(),
            "ctx-copy-link",
            "Copy link",
            &icons::LINK,
            url.clone(),
        );
        if changed {
            copy(
                menu,
                "ctx-copy-clean-link",
                "Copy link without tracking",
                &icons::SHIELD_CHECK,
                clean,
            )
        } else {
            menu
        }
    };
    let menu = download(
        menu,
        request,
        "ctx-download-link",
        "Download link",
        &url,
        false,
    );
    download(menu, request, "ctx-save-link", "Save link as…", &url, true)
}

fn bookmark(s: &mut State, url: &str) {
    s.store
        .bookmarks()
        .add(solene_store::ROOT_FOLDER, None, &host_of_url(url), url);
    let url = url.to_string();
    s.notify(
        Notice::new("Link bookmarked")
            .icon(&icons::STAR)
            .action("Undo", move |s, _| {
                s.store.bookmarks().remove_url(&url);
            }),
    );
}

fn image_entries<'t>(mut menu: Menu<'t>, request: &ContextMenuRequested) -> Menu<'t> {
    if request.kind != ContextMenuKind::Image {
        return menu;
    }
    menu = menu.line();
    let url = some(&request.page_url).map(str::to_string);
    if let Some(url) = url.clone().filter(|url| is_page_context_navigable(url)) {
        menu = entry(
            menu,
            "ctx-open-image-new-tab",
            "Open image in new tab",
            &icons::IMAGE,
            move |s, _| s.open_url_in_new_tab(&url),
        );
    }
    if let Some(url) = &url {
        menu = download(menu, request, "ctx-save-image", "Save image as…", url, true);
    }
    if request.image_can_be_copied {
        menu = engine(
            menu,
            request,
            "ctx-copy-image",
            "Copy image",
            &icons::COPY,
            ContextMenuAction::CopyImage,
        );
    }
    match url {
        // The address of an inlined image is the image itself.
        Some(url) if is_http_or_https(&url) => copy(
            menu,
            "ctx-copy-image-url",
            "Copy image link",
            &icons::LINK,
            url,
        ),
        _ => menu,
    }
}

fn media_entries<'t>(menu: Menu<'t>, request: &ContextMenuRequested) -> Menu<'t> {
    if request.kind != ContextMenuKind::Media && !request.has_media {
        return menu;
    }
    // The engine doesn't say how the player is set, so no entry claims to know.
    [
        (
            "ctx-media-play",
            "Play or pause",
            &icons::PLAY,
            ContextMenuAction::MediaTogglePlay,
        ),
        (
            "ctx-media-mute",
            "Mute or unmute",
            &icons::VOLUME_X,
            ContextMenuAction::MediaToggleMute,
        ),
        (
            "ctx-media-loop",
            "Repeat on or off",
            &icons::REFRESH_CW,
            ContextMenuAction::MediaToggleLoop,
        ),
        (
            "ctx-media-controls",
            "Show or hide controls",
            &icons::SLIDERS_HORIZONTAL,
            ContextMenuAction::MediaToggleControls,
        ),
        (
            "ctx-media-pip",
            "Picture in picture",
            &icons::PICTURE_IN_PICTURE_2,
            ContextMenuAction::MediaTogglePictureInPicture,
        ),
        (
            "ctx-media-fullscreen",
            "Full screen",
            &icons::MAXIMIZE,
            ContextMenuAction::MediaToggleFullscreen,
        ),
    ]
    .into_iter()
    .fold(menu.line(), |menu, (key, name, icon, action)| {
        engine(menu, request, key, name, icon, action)
    })
}

fn text_entries<'t>(s: &State, mut menu: Menu<'t>, request: &ContextMenuRequested) -> Menu<'t> {
    let selected = some(&request.selected_text).map(str::to_string);
    let editable = request.is_editable;
    if editable {
        menu = entry_if(
            menu.line(),
            selected.is_some(),
            "ctx-cut",
            "Cut",
            &icons::SCISSORS,
            |s, _| s.request_page_cut(),
        );
    }
    if editable || selected.is_some() {
        let text = selected.clone().unwrap_or_default();
        menu = if editable { menu } else { menu.line() };
        menu = entry_if(
            menu,
            selected.is_some(),
            "ctx-copy",
            "Copy",
            &icons::COPY,
            move |_, tx| tx.copy(text.clone()),
        );
    }
    if editable {
        menu = entry(
            menu,
            "ctx-paste",
            "Paste",
            &icons::CLIPBOARD_PASTE,
            |s, tx| {
                s.request_page_paste(tx);
            },
        );
        menu = engine(
            menu,
            request,
            "ctx-select-all",
            "Select all",
            &icons::TEXT_SELECT,
            ContextMenuAction::SelectAll,
        );
    }
    if let Some(text) = selected {
        let engine = search_engine(&s.config.search.default).name;
        let name = format!("Search {engine} for “{}”", snippet(&text, 24));
        menu = entry(
            menu,
            "ctx-search-selection",
            name,
            &icons::SEARCH,
            move |s, _| s.search_in_new_tab(&text),
        );
    }
    menu
}

fn snippet(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", flat[..at].trim_end()),
        None => flat,
    }
}

fn page_entries<'t>(s: &State, mut menu: Menu<'t>, request: &ContextMenuRequested) -> Menu<'t> {
    if request.kind != ContextMenuKind::Page {
        return menu;
    }
    // In a text field the menu is about the text.
    if !request.is_editable {
        let (back, forward) = s.history();
        menu = menu.line();
        for (enabled, key, action, icon) in [
            (back, "ctx-back", "page.back", &icons::ARROW_LEFT),
            (forward, "ctx-forward", "page.forward", &icons::ARROW_RIGHT),
            (
                s.can_reload(),
                "ctx-reload",
                "page.reload",
                &icons::ROTATE_CW,
            ),
        ] {
            menu = named(menu, s, enabled, key, action, icon);
        }
        menu = menu.line();
        if super::reader_available(s) {
            menu = named(
                menu,
                s,
                true,
                "ctx-reader",
                "page.reader",
                &icons::BOOK_OPEN,
            );
        }
        for (key, action, icon) in [
            ("ctx-save-page", "page.save", &icons::DOWNLOAD),
            ("ctx-print", "page.print", &icons::PRINTER),
            ("ctx-screenshot", "page.screenshot", &icons::CAMERA),
        ] {
            menu = named(menu, s, true, key, action, icon);
        }
    }
    let url = some(&request.page_url)
        .map(str::to_string)
        .or_else(|| s.external_page_url());
    menu = menu.line();
    if let Some(url) = url {
        menu = copy(
            menu,
            "ctx-copy-page-url",
            "Copy page link",
            &icons::LINK,
            url,
        );
    }
    if s.external_page_url().is_some() {
        menu = named(
            menu,
            s,
            true,
            "ctx-open-other-browser",
            "page.open_in_other_browser",
            &icons::EXTERNAL_LINK,
        );
    }
    if !request.is_editable {
        menu = named(
            menu.line(),
            s,
            true,
            "ctx-source",
            "page.source",
            &icons::FILE_CODE_2,
        );
        menu = named(
            menu,
            s,
            true,
            "ctx-devtools",
            "page.devtools",
            &icons::TERMINAL,
        );
    }
    menu
}

pub(super) fn overlay(s: &State, t: &ThemeTokens) -> Option<El> {
    let request = s.parts.tools.menu.as_ref()?;
    // Its own place, which can be the right half of a split.
    let [x, y, ..] = s.page_rect(request.view_id).unwrap_or_default();
    let at = [
        x + request.x.max(0) as f32,
        y + request.y.max(0) as f32,
        0.0,
        0.0,
    ];
    let mut menu = Menu::new(t, "context-menu").width(WIDTH);
    let extensions = request.extension_menus_json.as_deref();
    if let Some((json, open)) = extensions.zip(s.parts.tools.menu_group) {
        menu = match menu_extensions::opened(menu, json, request.view_id, open) {
            Ok(menu) => return Some(placed(menu, at)),
            Err(menu) => menu,
        };
    }
    menu = link_entries(s, menu, request);
    menu = image_entries(menu, request);
    menu = media_entries(menu, request);
    menu = text_entries(s, menu, request);
    menu = page_entries(s, menu, request);
    if let Some(json) = extensions {
        menu = menu_extensions::append(menu, json, request.view_id);
    }
    Some(placed(menu, at))
}

fn placed(menu: Menu<'_>, at: [f32; 4]) -> El {
    menu.build()
        .label("Context menu")
        .anchored_rect_fit(at, Side::Bottom, Align::Start, 0.0)
        .modal_tx(true, on(close))
}

#[derive(Clone, Copy)]
pub(super) enum Example {
    Link,
    Page,
    Image,
    Text,
    Edit,
    Media,
}

pub(super) fn scene(s: &mut State, example: Example) {
    super::scene_page(s, 12);
    let kind = match example {
        Example::Link => ContextMenuKind::Link,
        Example::Image => ContextMenuKind::Image,
        Example::Media => ContextMenuKind::Media,
        _ => ContextMenuKind::Page,
    };
    let page = "https://en.wikipedia.org/wiki/Web_browser";
    let text = matches!(example, Example::Text | Example::Edit);
    s.parts.tools.menu = Some(ContextMenuRequested {
        view_id: solene_core::ViewId::new(12),
        kind,
        x: 420,
        y: 160,
        is_editable: matches!(example, Example::Edit),
        link_url: matches!(example, Example::Link)
            .then(|| format!("{page}?utm_source=newsletter&action=raw")),
        page_url: Some(if matches!(example, Example::Image) {
            "https://upload.wikimedia.org/browser.png".to_string()
        } else {
            page.to_string()
        }),
        selected_text: text.then(|| "the first graphical web browser".to_string()),
        image_can_be_copied: matches!(example, Example::Image),
        image_mime_type: None,
        has_media: matches!(example, Example::Media),
        extension_menus_json: matches!(example, Example::Page).then(|| {
            r#"[{"extension_name":"Dark Reader","items":[
                {"id":7,"type":"checkbox","title":"On for this site","checked":true},
                {"id":8,"type":"normal","title":"Open settings"}]}]"#
                .to_string()
        }),
    });
}

#[cfg(test)]
mod tests;
