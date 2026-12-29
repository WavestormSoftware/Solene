//! The rows for the settings page: ads, connections, proxy, sites and data.

use rune::{Cx, El, Key, KeyEvent, TextEdit, Tx, col, el, row};
use solene_core::settings::{Kind, setting};
use solene_core::{Config, Value};
use solene_services::adblock::{Category, Entry, check_rules, find_list};

use super::blocking::{self, Status, lists_with, set_my_rules, status, update_now};
use super::{Forget, preferences, proxy};
use crate::icons;
use crate::shell::Shell;
use crate::state::State;
use crate::theme::ThemeTokens;
use crate::ui::{self, Field, IconButton, MEDIUM, REGULAR, Tone, size, sp};

/// Fields with text. They are saved with Enter or when the focus leaves, not
/// with every key: half an address is no address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Text {
    DnsServer,
    // The password belongs to address and user, so it is saved after them.
    ProxyUrl,
    ProxyUser,
    ProxyPassword,
    ProxyBypass,
    NewList,
    MyRules,
}

const TEXTS: [Text; 7] = [
    Text::DnsServer,
    Text::ProxyUrl,
    Text::ProxyUser,
    Text::ProxyPassword,
    Text::ProxyBypass,
    Text::NewList,
    Text::MyRules,
];

impl Text {
    fn key(self) -> &'static str {
        match self {
            Self::DnsServer => "privacy-dns-server",
            Self::ProxyUrl => "privacy-proxy-url",
            Self::ProxyUser => "privacy-proxy-user",
            Self::ProxyPassword => "privacy-proxy-password",
            Self::ProxyBypass => "privacy-proxy-bypass",
            Self::NewList => "privacy-new-list",
            Self::MyRules => "privacy-my-rules",
        }
    }

    fn setting(self) -> Option<&'static str> {
        match self {
            Self::DnsServer => Some("privacy.dns_server"),
            Self::ProxyUrl => Some("network.proxy_url"),
            Self::ProxyUser => Some("network.proxy_user"),
            _ => None,
        }
    }

    fn stored(self, s: &State) -> String {
        match self {
            Self::ProxyBypass => s.config.list("network.proxy_bypass").join(", "),
            Self::MyRules => blocking::my_rules(s),
            _ => self
                .setting()
                .map(|key| s.config.text(key))
                .unwrap_or_default(),
        }
    }
}

#[derive(Default)]
struct Draft {
    edit: TextEdit,
    dirty: bool,
}

#[derive(Default)]
pub(super) struct Form {
    drafts: [Draft; TEXTS.len()],
    /// The filter lists are unfolded.
    lists_open: bool,
}

fn draft(s: &State, text: Text) -> &Draft {
    &s.parts.privacy.form.drafts[text as usize]
}

fn draft_mut(s: &mut State, text: Text) -> &mut Draft {
    &mut s.parts.privacy.form.drafts[text as usize]
}

/// Keep the fields equal to the settings, and save what was typed once the
/// focus is somewhere else.
pub(super) fn poll(s: &mut State) {
    for text in TEXTS {
        let focused = s.focused_key.as_deref() == Some(text.key());
        if draft(s, text).dirty {
            // An address for a new list waits for its button.
            if !focused && text != Text::NewList {
                save(s, text);
            }
        } else if !focused {
            let stored = text.stored(s);
            if draft(s, text).edit.text != stored {
                draft_mut(s, text).edit = TextEdit::new(stored);
            }
        }
    }
}

fn save(s: &mut State, text: Text) {
    let draft = draft_mut(s, text);
    draft.dirty = false;
    let typed = draft.edit.text.clone();
    match text {
        Text::ProxyPassword => {
            draft.edit = TextEdit::default();
            // The account has to be the one that is on the screen.
            for other in [Text::ProxyUrl, Text::ProxyUser] {
                if self::draft(s, other).dirty {
                    save(s, other);
                }
            }
            proxy::set_proxy_password(s, typed);
        }
        Text::ProxyBypass => {
            let hosts = typed
                .split([',', ' ', ';'])
                .filter(|host| !host.is_empty())
                .map(String::from)
                .collect();
            set(s, "network.proxy_bypass", Value::List(hosts));
        }
        Text::MyRules => {
            set_my_rules(s, typed);
        }
        Text::NewList => add_list(s, typed.trim()),
        _ => {
            if let Some(key) = text.setting() {
                set(s, key, Value::Text(typed.trim().to_string()));
            }
        }
    }
}

fn set(s: &mut State, key: &'static str, value: Value) {
    s.update_settings(|config: &mut Config| {
        config.set(key, value);
    });
}

fn is_list_address(address: &str) -> bool {
    address
        .strip_prefix("https://")
        .is_some_and(|rest| rest.contains('.') && !rest.contains([' ', '@']))
}

fn add_list(s: &mut State, address: &str) {
    if !is_list_address(address) {
        draft_mut(s, Text::NewList).dirty = true;
        return;
    }
    let mut lists = s.config.list("privacy.adblock_custom");
    if !lists.iter().any(|known| known == address) {
        lists.push(address.to_string());
        set(s, "privacy.adblock_custom", Value::List(lists));
    }
    draft_mut(s, Text::NewList).edit = TextEdit::default();
}

// ---------------------------------------------------------------- rows

/// Everything this part has to set, in groups with a title.
pub(crate) fn settings_section(s: &State, t: &ThemeTokens, _cx: &mut Cx<Shell>) -> Option<El> {
    Some(
        col()
            .key("privacy-section")
            .w_full()
            .gap(sp(t, 32.0))
            .child(titled(t, "Ads and trackers", ads(s, t)))
            .child(titled(t, "Connections", connections(s, t)))
            .children(site_rows(s, t).map(|rows| titled(t, "Sites with their own settings", rows)))
            .child(titled(t, "Browsing data", data(s, t))),
    )
}

pub(crate) fn proxy_section(s: &State, t: &ThemeTokens) -> El {
    titled(t, "Proxy", proxy_rows(s, t))
}

fn titled(t: &ThemeTokens, title: &str, rows: Vec<El>) -> El {
    col()
        .key(title.to_string())
        .w_full()
        .gap(sp(t, 12.0))
        .child(ui::section_title(t, title))
        .child(ui::group(t, rows))
}

fn texts(key: &str) -> (&'static str, &'static str) {
    setting(key).map_or(("", ""), |setting| (setting.label, setting.help))
}

/// A choice from the settings list, with its own words.
fn choice(s: &State, t: &ThemeTokens, key: &'static str) -> El {
    let (label, help) = texts(key);
    let options = match setting(key).map(|setting| setting.kind) {
        Some(Kind::Choice(_, options)) => options,
        _ => &[],
    };
    let options = options
        .iter()
        .map(|(value, name)| (value.to_string(), name.to_string()))
        .collect();
    let id = key.replace(['.', '_'], "-");
    let open = s.popover.as_deref() == Some(&id);
    let control = ui::select(
        t,
        &id,
        label,
        options,
        &s.config.text(key),
        open,
        move |s, value, _tx| set(s, key, Value::text(value)),
    );
    ui::setting_row(t, label, help, control)
}

fn toggle(s: &State, t: &ThemeTokens, key: &'static str) -> El {
    let (label, help) = texts(key);
    let control = ui::switch(
        t,
        key.replace(['.', '_'], "-"),
        label,
        s.config.on(key),
        move |s, on, _tx| set(s, key, Value::Bool(on)),
    );
    ui::setting_row(t, label, help, control)
}

struct Input<'a> {
    text: Text,
    label: &'a str,
    note: &'a str,
    hint: &'a str,
    error: Option<&'a str>,
}

fn field(s: &State, t: &ThemeTokens, input: &Input<'_>) -> El {
    let text = input.text;
    let mut field = Field::new(text.key(), input.label, &draft(s, text).edit)
        .hint(input.hint)
        .error(input.error);
    if text == Text::ProxyPassword {
        field = field.secret();
    }
    field.build(
        t,
        move |s| &mut draft_mut(s, text).edit,
        move |s, _tx| draft_mut(s, text).dirty = true,
        move |s, event: &KeyEvent, _tx| {
            let enter = matches!(event.key, Key::Enter);
            if enter {
                save(s, text);
            }
            enter
        },
    )
}

fn field_row(s: &State, t: &ThemeTokens, input: &Input<'_>) -> El {
    let control = el()
        .w(260.0)
        .shrink()
        .min_w(120.0)
        .child(field(s, t, input));
    ui::setting_row(t, input.label, input.note, control)
}

fn note(t: &ThemeTokens, value: impl Into<String>) -> El {
    ui::words(t, value, size::SMALL, REGULAR, t.text_muted).wrap()
}

fn plural(count: u64, one: &str, many: &str) -> String {
    let mut digits = count.to_string();
    let mut at = digits.len();
    while at > 3 {
        at -= 3;
        digits.insert(at, ' ');
    }
    format!("{digits} {}", if count == 1 { one } else { many })
}

fn ago(updated: i64) -> String {
    let minutes = (solene_store::now() / 1000 - updated).max(0) / 60;
    match minutes {
        0..60 => "less than an hour ago".into(),
        60..1440 => format!("{} ago", plural(minutes as u64 / 60, "hour", "hours")),
        _ => format!("{} ago", plural(minutes as u64 / 1440, "day", "days")),
    }
}

fn state_of_lists(status: &Status) -> String {
    if status.updating {
        return "Updating the filter lists".into();
    }
    match status.updated {
        Some(at) => format!(
            "{} rules, updated {}",
            plural(status.rules as u64, "", "").trim_end(),
            ago(at)
        ),
        None => "The filter lists aren't here yet".into(),
    }
}

fn ads(s: &State, t: &ThemeTokens) -> Vec<El> {
    let status = status(s);
    let mut rows = vec![choice(s, t, "privacy.adblock")];
    let blocked = format!(
        "{} today, {} in total",
        plural(status.blocked_today, "request", "requests"),
        plural(status.blocked_total, "", "").trim_end()
    );
    rows.push(ui::setting_row(
        t,
        "Blocked",
        "",
        ui::number(t, blocked, size::BODY, REGULAR, t.text_secondary),
    ));
    if super::blocking::rests(s) {
        let note = "Solene's own blocker rests while uBlock Origin runs. Strict uses both.";
        let name = "uBlock Origin blocks ads and trackers";
        rows.push(ui::setting_row(t, name, note, rune::el()));
    }
    if !status.on {
        return rows;
    }
    // Private windows use the lists and never fetch any.
    if !s.private_window {
        let error = status.error.clone().unwrap_or_default();
        let can_update = !status.updating && !status.lists.is_empty();
        let update = ui::button_if(
            t,
            "privacy-update-lists",
            "Update now",
            Tone::Normal,
            can_update,
            |s, _tx| update_now(s),
        );
        rows.push(ui::setting_row(t, &state_of_lists(&status), &error, update));
    }
    if !status.lists.is_empty() {
        let open = s.parts.privacy.form.lists_open;
        let on = status.lists.iter().filter(|list| list.enabled).count();
        let button = ui::button(
            t,
            "privacy-lists",
            if open { "Hide" } else { "Choose" },
            Tone::Normal,
            |s, tx| {
                let open = &mut s.parts.privacy.form.lists_open;
                *open = !*open;
                tx.motion(s.motion().standard());
            },
        )
        .expanded(open);
        let note = format!("{on} of {} are on", status.lists.len());
        rows.push(ui::setting_row(t, "Filter lists", &note, button));
        if open {
            rows.extend(status.lists.iter().map(|list| list_row(t, list)));
            rows.push(new_list(s, t));
        }
    }
    rows.push(own_rules(s, t));
    rows
}

fn list_row(t: &ThemeTokens, list: &Entry) -> El {
    let known = find_list(&list.id);
    let mut about = match known {
        Some(known) if known.category == Category::Annoyances => {
            format!("{} Part of Strict.", known.description)
        }
        Some(known) => known.description.to_string(),
        None => "Added by you.".to_string(),
    };
    if list.failing {
        about.push_str(" The last download failed.");
    }
    let id = list.id.clone();
    let key = format!("privacy-list-{id}");
    let control = if known.is_some() {
        ui::switch(
            t,
            key,
            list.name.clone(),
            list.enabled,
            move |s, on, _tx| {
                let lists = lists_with(s, &id, on);
                set(s, "privacy.adblock_lists", Value::List(lists));
            },
        )
    } else {
        let name = format!("Remove {}", list.name);
        IconButton::new(key, name, &icons::TRASH_2)
            .small()
            .build(t, move |s: &mut State, _tx: &mut Tx| remove_list(s, &id))
    };
    // The name of a list the user added comes from the list itself.
    let copy = col()
        .gap(3.0)
        .min_w(0.0)
        .grow(1.0)
        .child(ui::plain(t, list.name.clone(), size::BODY, MEDIUM, t.text).truncate())
        .child(note(t, about));
    row()
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 10.0))
        .gap(sp(t, 24.0))
        .center_y()
        .child(copy)
        .child(control)
}

fn remove_list(s: &mut State, id: &str) {
    let Some(url) = blocking::custom_url(s, id) else {
        return;
    };
    let mut lists = s.config.list("privacy.adblock_custom");
    lists.retain(|known| known.trim() != url);
    set(s, "privacy.adblock_custom", Value::List(lists));
}

fn new_list(s: &State, t: &ThemeTokens) -> El {
    let typed = draft(s, Text::NewList).edit.text.trim().to_string();
    let begins = "https://".starts_with(&typed) || typed.starts_with("https://");
    let input = Input {
        text: Text::NewList,
        label: "Address of a filter list",
        note: "",
        hint: "https://example.org/list.txt",
        error: (!begins).then_some("The address has to start with https://"),
    };
    let add = ui::button_if(
        t,
        "privacy-add-list",
        "Add",
        Tone::Normal,
        is_list_address(&typed),
        |s, _tx| save(s, Text::NewList),
    );
    row()
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 12.0))
        .gap(sp(t, 8.0))
        .child(el().grow(1.0).min_w(0.0).child(field(s, t, &input)))
        .child(add)
}

fn own_rules(s: &State, t: &ThemeTokens) -> El {
    let draft = draft(s, Text::MyRules);
    let wrong = check_rules(&draft.edit.text);
    let mut body = col()
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 14.0))
        .gap(sp(t, 8.0))
        .child(ui::words(t, "Your own rules", size::BODY, MEDIUM, t.text))
        .child(note(t, "One rule on each line, as in uBlock Origin."))
        .child(ui::text_area(
            t,
            Text::MyRules.key(),
            "Your own rules",
            "||ads.example.org^",
            &draft.edit,
            96.0,
            |s| &mut draft_mut(s, Text::MyRules).edit,
            |s, _tx| draft_mut(s, Text::MyRules).dirty = true,
        ));
    if let Some(first) = wrong.first() {
        let text = format!("Line {} is skipped: {}", first.line, first.message);
        body = body.child(
            ui::words(t, text, size::SMALL, REGULAR, t.danger)
                .key("privacy-rules-error")
                .wrap(),
        );
    }
    body
}

fn connections(s: &State, t: &ThemeTokens) -> Vec<El> {
    let mut rows = vec![choice(s, t, "privacy.https"), choice(s, t, "privacy.dns")];
    if s.config.text("privacy.dns") == "custom" {
        let (label, help) = texts("privacy.dns_server");
        let typed = &draft(s, Text::DnsServer).edit.text;
        let wrong = !typed.trim().is_empty() && !preferences::is_dns_server(typed);
        rows.push(field_row(
            s,
            t,
            &Input {
                text: Text::DnsServer,
                label,
                note: help,
                hint: "https://dns.example/dns-query",
                error: wrong.then_some("This is no address of a DNS server"),
            },
        ));
    }
    rows.push(toggle(s, t, "privacy.gpc"));
    rows
}

fn proxy_rows(s: &State, t: &ThemeTokens) -> Vec<El> {
    let mut rows = vec![choice(s, t, "network.proxy")];
    let mode = s.config.text("network.proxy");
    if mode != "manual" && mode != "private" {
        return rows;
    }
    let typed = &draft(s, Text::ProxyUrl).edit.text;
    let (label, help) = texts("network.proxy_url");
    rows.push(field_row(
        s,
        t,
        &Input {
            text: Text::ProxyUrl,
            label,
            note: help,
            hint: "socks5h://127.0.0.1:9050",
            error: match proxy::address(typed) {
                Err(why) if !typed.is_empty() => Some(why),
                _ => None,
            },
        },
    ));
    let user = Input {
        text: Text::ProxyUser,
        label: texts("network.proxy_user").0,
        note: "",
        hint: "Optional",
        error: None,
    };
    rows.push(field_row(s, t, &user));
    if !draft(s, Text::ProxyUser).edit.text.trim().is_empty() {
        let password = Input {
            text: Text::ProxyPassword,
            label: "Password",
            note: "Kept in your desktop's keyring, not in Solene's files.",
            hint: if proxy::has_password(s) { "Saved" } else { "" },
            error: None,
        };
        rows.push(field_row(s, t, &password));
    }
    let (label, help) = texts("network.proxy_bypass");
    let bypass = Input {
        text: Text::ProxyBypass,
        label,
        note: help,
        hint: "",
        error: None,
    };
    rows.push(field_row(s, t, &bypass));
    rows
}

/// "Zoom 125 %, muted" for the values that are kept for a site.
fn describe(values: &[(String, String)]) -> String {
    let parts: Vec<String> = values
        .iter()
        .filter_map(|(key, value)| {
            let on = value == "true";
            Some(match key.as_str() {
                "zoom" => format!("zoom {:.0} %", value.parse::<f64>().ok()? * 100.0),
                "popups" => if on {
                    "pop-ups allowed"
                } else {
                    "pop-ups blocked"
                }
                .into(),
                "muted" => if on { "muted" } else { "not muted" }.into(),
                "ad_blocking_off" if on => "ads not blocked".into(),
                "passwords_never" if on => "never asks for passwords".into(),
                "javascript" if !on => "JavaScript off".into(),
                "external_apps" => format!("opens {} links", value.replace(' ', ", ")),
                _ => return None,
            })
        })
        .collect();
    let text = parts.join(", ");
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn site_rows(s: &State, t: &ThemeTokens) -> Option<Vec<El>> {
    const MOST: usize = 50;
    let mut rows: Vec<El> = Vec::new();
    let mut left = 0;
    for site in s.store.sites().list() {
        let about = describe(&site.values);
        if about.is_empty() {
            continue;
        }
        if rows.len() == MOST {
            left += 1;
            continue;
        }
        let name = site
            .origin
            .strip_prefix("https://")
            .unwrap_or(&site.origin)
            .to_string();
        let origin = site.origin.clone();
        let copy = col()
            .gap(3.0)
            .min_w(0.0)
            .grow(1.0)
            .child(ui::plain(t, name.clone(), size::BODY, MEDIUM, t.text).truncate())
            .child(note(t, about));
        let reset = IconButton::new(
            format!("privacy-site-{}", site.origin),
            format!("Forget the settings of {name}"),
            &icons::X,
        )
        .small()
        .build(t, move |s: &mut State, _tx: &mut Tx| {
            super::forget_site(s, &origin);
        });
        rows.push(
            row()
                .key(format!("privacy-site-row-{}", site.origin))
                .w_full()
                .px(sp(t, 16.0))
                .py(sp(t, 10.0))
                .gap(sp(t, 24.0))
                .center_y()
                .child(copy)
                .child(reset),
        );
    }
    if left > 0 {
        let text = format!("And {} more", plural(left, "site", "sites"));
        rows.push(row().px(sp(t, 16.0)).py(sp(t, 12.0)).child(note(t, text)));
    }
    (!rows.is_empty()).then_some(rows)
}

fn data(s: &State, t: &ThemeTokens) -> Vec<El> {
    let mut rows = vec![toggle(s, t, "privacy.history")];
    let (label, _) = texts("privacy.clear_on_exit");
    let chosen = s.config.list("privacy.clear_on_exit");
    let mut kinds = col()
        .w_full()
        .px(sp(t, 16.0))
        .py(sp(t, 14.0))
        .gap(sp(t, 12.0))
        .child(ui::words(t, label, size::BODY, MEDIUM, t.text));
    for kind in Forget::ALL {
        let id = kind.id();
        let is_on = chosen.iter().any(|known| known == id);
        kinds = kinds.child(
            row()
                .w_full()
                .gap(sp(t, 24.0))
                .center_y()
                .child(
                    ui::words(t, kind.label(), size::BODY, REGULAR, t.text_secondary)
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(ui::switch(
                    t,
                    format!("privacy-exit-{id}"),
                    format!("{label}: {}", kind.label()),
                    is_on,
                    move |s, on, _tx| {
                        let mut chosen = s.config.list("privacy.clear_on_exit");
                        chosen.retain(|known| known != id);
                        if on {
                            chosen.push(id.to_string());
                        }
                        set(s, "privacy.clear_on_exit", Value::List(chosen));
                    },
                )),
        );
    }
    rows.push(kinds);
    rows
}
