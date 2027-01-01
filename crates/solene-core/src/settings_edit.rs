//! Comment-preserving edits to `solene.toml`.
//!
//! The Settings page edits the same file a user edits by hand. This module
//! updates only the keys Solene knows, in place, keeping
//! every full-line and trailing comment, every unknown section/key and the
//! original ordering. Missing known keys or sections are appended.
//!
//! It is deliberately line-based rather than a serializer: serde-style TOML
//! output would discard comments, unknown data and ordering.

use std::collections::{BTreeMap, BTreeSet};

use crate::config::{Config, LayoutConfig, ToolbarConfig};
use crate::settings::{SETTINGS, Value};

/// Sections that are always written out, in this order.
const CORE_SECTIONS: [&str; 5] = ["layout", "toolbar", "appearance", "search", "keys"];

/// Every section Solene owns: the core ones, then those from `crate::settings`.
fn known_sections() -> Vec<&'static str> {
    let mut sections = CORE_SECTIONS.to_vec();
    for setting in SETTINGS {
        let table = setting.key.split('.').next().unwrap_or_default();
        if !sections.contains(&table) {
            sections.push(table);
        }
    }
    sections
}

fn format_value(value: &Value) -> String {
    match value {
        Value::Bool(value) => format_bool(*value),
        Value::Int(value) => value.to_string(),
        Value::Text(value) => quote(value),
        Value::List(items) => format_array(items),
    }
}

pub(crate) fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            ch if ch.is_control() => {
                out.push_str(&format!("\\u{:04X}", ch as u32));
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

fn format_array(items: &[String]) -> String {
    let values: Vec<String> = items.iter().map(|item| quote(item)).collect();
    format!("[{}]", values.join(", "))
}

fn format_bool(value: bool) -> String {
    if value {
        "true".to_string()
    } else {
        "false".to_string()
    }
}

fn layout_fields(config: &LayoutConfig) -> Vec<(&'static str, String)> {
    vec![
        ("tabs", quote(config.tabs.as_str())),
        ("sidebar_side", quote(config.sidebar_side.as_str())),
        ("sidebar_width", config.sidebar_width.to_string()),
        ("collapsed", format_bool(config.collapsed)),
        ("frameless", format_bool(config.frameless)),
        ("page_card", format_bool(config.page_card)),
    ]
}

fn toolbar_fields(config: &ToolbarConfig) -> Vec<(&'static str, String)> {
    vec![
        ("left", format_array(&config.left)),
        ("right", format_array(&config.right)),
        ("address_bar", quote(config.address_bar.as_str())),
        ("address_shows", quote(config.address_shows.as_str())),
    ]
}

fn appearance_fields(config: &crate::config::AppearanceConfig) -> Vec<(&'static str, String)> {
    vec![
        ("mode", quote(config.mode.as_str())),
        ("theme", quote(&config.theme)),
        ("density", quote(config.density.as_str())),
        ("accent", quote(&config.accent)),
    ]
}

fn search_fields(config: &crate::config::SearchConfig) -> Vec<(&'static str, String)> {
    vec![
        ("default", quote(&config.default)),
        ("bangs", format_bool(config.bangs)),
        ("suggestions", format_bool(config.suggestions)),
    ]
}

/// Keys to write when the file doesn't have them yet: the typed fields always,
/// the others only once they differ from their default.
fn known_fields(section: &str, config: &Config) -> Vec<(&'static str, String)> {
    let mut fields = typed_fields(section, config);
    for setting in SETTINGS {
        let Some((table, key)) = setting.key.split_once('.') else {
            continue;
        };
        if table == section
            && let Some(value) = config.extra.get(setting.key)
        {
            fields.push((key, format_value(value)));
        }
    }
    fields
}

fn typed_fields(section: &str, config: &Config) -> Vec<(&'static str, String)> {
    match section {
        "layout" => layout_fields(&config.layout),
        "toolbar" => toolbar_fields(&config.toolbar),
        "appearance" => appearance_fields(&config.appearance),
        "search" => search_fields(&config.search),
        _ => Vec::new(),
    }
}

fn known_value(section: &str, key: &str, config: &Config) -> Option<String> {
    typed_fields(section, config)
        .into_iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value)
        .or_else(|| {
            let name = format!("{section}.{key}");
            let renamed = crate::config::RENAMED.iter().find(|(now, old)| {
                *old == key && now.split_once('.').is_some_and(|(at, _)| at == section)
            });
            let setting = crate::settings::setting(renamed.map_or(&name, |(now, _)| now))?;
            Some(format_value(&config.get(setting.key)))
        })
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ScanState {
    single_basic: bool,
    single_literal: bool,
    multi_basic: bool,
    multi_literal: bool,
    escape: bool,
    depth: i32,
}

/// Scan one line of a TOML value, updating string/bracket state. Returns the
/// byte offset of a comment outside strings on this line.
pub(crate) fn scan_value_line(state: &mut ScanState, line: &str, start: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut i = start.min(bytes.len());
    while i < bytes.len() {
        if state.multi_basic {
            if state.escape {
                state.escape = false;
                i += 1;
                continue;
            }
            if bytes[i] == b'\\' {
                state.escape = true;
                i += 1;
                continue;
            }
            if bytes[i] == b'"' && bytes[i..].starts_with(b"\"\"\"") {
                state.multi_basic = false;
                i += 3;
                continue;
            }
            i += 1;
            continue;
        }
        if state.multi_literal {
            if bytes[i] == b'\'' && bytes[i..].starts_with(b"'''") {
                state.multi_literal = false;
                i += 3;
                continue;
            }
            i += 1;
            continue;
        }
        if state.single_basic {
            if state.escape {
                state.escape = false;
                i += 1;
                continue;
            }
            if bytes[i] == b'\\' {
                state.escape = true;
                i += 1;
                continue;
            }
            if bytes[i] == b'"' {
                state.single_basic = false;
            }
            i += 1;
            continue;
        }
        if state.single_literal {
            if bytes[i] == b'\'' {
                state.single_literal = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'#' => return Some(i),
            b'"' => {
                if bytes[i..].starts_with(b"\"\"\"") {
                    state.multi_basic = true;
                    i += 3;
                } else {
                    state.single_basic = true;
                    i += 1;
                }
            }
            b'\'' => {
                if bytes[i..].starts_with(b"'''") {
                    state.multi_literal = true;
                    i += 3;
                } else {
                    state.single_literal = true;
                    i += 1;
                }
            }
            b'[' | b'{' => {
                state.depth += 1;
                i += 1;
            }
            b']' | b'}' => {
                if state.depth > 0 {
                    state.depth -= 1;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    // Single-line TOML strings cannot span lines. In malformed input reset
    // them so one broken line cannot swallow the rest of the file.
    state.single_basic = false;
    state.single_literal = false;
    state.escape = false;
    None
}

fn scan_complete(state: &ScanState) -> bool {
    !state.multi_basic && !state.multi_literal && state.depth <= 0
}

pub(crate) fn parse_section_header(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let after = &trimmed[1..];
    let (inner, rest, array_table) = if let Some(double) = after.strip_prefix('[') {
        let idx = double.find("]]")?;
        (&double[..idx], &double[idx + 2..], true)
    } else {
        let single = after;
        let idx = single.find(']')?;
        (&single[..idx], &single[idx + 1..], false)
    };
    let rest = rest.trim_start();
    if !rest.is_empty() && !rest.starts_with('#') {
        return None;
    }
    let name = inner.trim();
    if name.is_empty() {
        return None;
    }
    if array_table {
        Some(format!("[[{name}]]"))
    } else {
        Some(name.to_string())
    }
}

/// Find the `=` that separates a key from its value, skipping quoted keys.
pub(crate) fn find_key_equals(line: &str) -> Option<(usize, String)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] == b'#' || bytes[i] == b'[' {
        return None;
    }
    let start = i;
    let mut in_basic = false;
    let mut in_literal = false;
    let mut escape = false;
    while i < bytes.len() {
        let byte = bytes[i];
        if in_basic {
            if escape {
                escape = false;
            } else if byte == b'\\' {
                escape = true;
            } else if byte == b'"' {
                in_basic = false;
            }
            i += 1;
            continue;
        }
        if in_literal {
            if byte == b'\'' {
                in_literal = false;
            }
            i += 1;
            continue;
        }
        match byte {
            b'"' => {
                in_basic = true;
                i += 1;
            }
            b'\'' => {
                in_literal = true;
                i += 1;
            }
            b'=' => {
                let token = line[start..i].trim();
                if token.is_empty() {
                    return None;
                }
                return Some((i, token.to_string()));
            }
            b'#' => return None,
            _ => i += 1,
        }
    }
    None
}

fn unescape_basic(inner: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next()? {
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            'b' => out.push('\u{08}'),
            'f' => out.push('\u{0c}'),
            'u' => {
                let mut hex = String::new();
                for _ in 0..4 {
                    hex.push(chars.next()?);
                }
                let value = u32::from_str_radix(&hex, 16).ok()?;
                out.push(char::from_u32(value)?);
            }
            'U' => {
                let mut hex = String::new();
                for _ in 0..8 {
                    hex.push(chars.next()?);
                }
                let value = u32::from_str_radix(&hex, 16).ok()?;
                out.push(char::from_u32(value)?);
            }
            other => out.push(other),
        }
    }
    Some(out)
}

pub(crate) fn parse_key_token(token: &str) -> Option<String> {
    if let Some(rest) = token.strip_prefix('"') {
        let inner = rest.strip_suffix('"')?;
        return unescape_basic(inner);
    }
    if let Some(rest) = token.strip_prefix('\'') {
        return Some(rest.strip_suffix('\'')?.to_string());
    }
    Some(token.to_string())
}

#[derive(Debug, Clone)]
struct KeyStmt {
    start: usize,
    end: usize,
    section: Option<String>,
    key: String,
    /// Original line from start through whitespace after `=`.
    prefix: String,
    /// Trailing whitespace and comment from the final line of the value.
    suffix: String,
    /// Comments found on continuation lines of a multi-line value, kept as
    /// full comment lines after rewriting the value onto one line.
    interior_comments: Vec<String>,
}

fn comment_line_from(line: &str, comment_at: usize) -> String {
    let leading: String = line
        .chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .collect();
    format!("{leading}{}", &line[comment_at..])
}

fn standalone_comment(suffix: &str) -> Option<String> {
    if !suffix.contains('#') {
        return None;
    }
    Some(suffix.trim_start().to_string())
}

fn rewrite_stmt(stmt: &KeyStmt, value: &str) -> Vec<String> {
    let mut lines = vec![format!("{}{}{}", stmt.prefix, value, stmt.suffix)];
    lines.extend(stmt.interior_comments.iter().cloned());
    lines
}

/// Update `existing` so it parses to `config`, preserving comments, unknown
/// keys/sections and ordering. Returns the new file text.
pub fn update_config_text(existing: &str, config: &Config) -> String {
    let known = known_sections();
    let crlf = existing.contains("\r\n");
    let trailing_newline = existing.ends_with('\n') || existing.is_empty();
    let mut lines: Vec<String> = existing
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line).to_string())
        .collect();
    if existing.ends_with('\n') && !lines.is_empty() {
        lines.pop();
    }
    if existing.is_empty() {
        lines.clear();
    }

    let mut stmts: BTreeMap<usize, KeyStmt> = BTreeMap::new();
    let mut headers: Vec<(usize, String)> = Vec::new();
    let mut current_section: Option<String> = None;

    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        if let Some(section) = parse_section_header(line) {
            headers.push((i, section.clone()));
            current_section = Some(section);
            i += 1;
            continue;
        }
        if let Some((eq, token)) = find_key_equals(line)
            && let Some(key) = parse_key_token(&token)
        {
            let after_eq = &line[eq + 1..];
            let skipped = after_eq.len() - after_eq.trim_start().len();
            let value_start = eq + 1 + skipped;
            let prefix = line[..value_start].to_string();

            let mut state = ScanState::default();
            let start_comment = scan_value_line(&mut state, line, value_start);
            let mut end = i;
            let mut final_comment = start_comment;
            let mut interior_comments = Vec::new();
            if !scan_complete(&state) {
                if let Some(pos) = start_comment {
                    interior_comments.push(comment_line_from(line, pos));
                }
                loop {
                    let next = end + 1;
                    if next >= lines.len() {
                        break;
                    }
                    end = next;
                    let comment = scan_value_line(&mut state, &lines[end], 0);
                    final_comment = comment;
                    if scan_complete(&state) {
                        break;
                    }
                    if let Some(pos) = comment {
                        interior_comments.push(comment_line_from(&lines[end], pos));
                    }
                }
            }

            let end_line = &lines[end];
            let search_from = if end == i { value_start } else { 0 };
            let content_end = final_comment.unwrap_or(end_line.len()).max(search_from);
            let before = &end_line[search_from..content_end.min(end_line.len())];
            let value_end = search_from + before.trim_end().len();
            let suffix = if final_comment.is_some() {
                end_line[value_end..].to_string()
            } else {
                String::new()
            };

            let stmt = KeyStmt {
                start: i,
                end,
                section: current_section.clone(),
                key,
                prefix,
                suffix,
                interior_comments,
            };
            stmts.insert(i, stmt);
            i = end + 1;
            continue;
        }
        i += 1;
    }

    let mut replacements: Vec<Option<Vec<String>>> = vec![None; lines.len()];
    let mut seen_sections: BTreeSet<String> = BTreeSet::new();
    let mut seen_fields: BTreeSet<(String, String)> = BTreeSet::new();
    let mut seen_bindings: BTreeSet<String> = BTreeSet::new();
    // Empty known sections still exist even without any key statements.
    for (_, name) in &headers {
        if known.contains(&name.as_str()) {
            seen_sections.insert(name.clone());
        }
    }

    for stmt in stmts.values() {
        let known_section = stmt
            .section
            .as_deref()
            .filter(|section| known.contains(section));
        let Some(section) = known_section else {
            continue;
        };
        seen_sections.insert(section.to_string());
        if section == "keys" {
            if let Some(action) = config.keys.get(&stmt.key) {
                seen_bindings.insert(stmt.key.clone());
                let new_lines = rewrite_stmt(stmt, &quote(action));
                for slot in &mut replacements[stmt.start..=stmt.end] {
                    *slot = Some(Vec::new());
                }
                replacements[stmt.start] = Some(new_lines);
            } else {
                let mut keep = Vec::new();
                if let Some(comment) = standalone_comment(&stmt.suffix) {
                    keep.push(comment);
                }
                keep.extend(stmt.interior_comments.iter().cloned());
                for slot in &mut replacements[stmt.start..=stmt.end] {
                    *slot = Some(Vec::new());
                }
                replacements[stmt.start] = Some(keep);
            }
        } else if let Some(value) = known_value(section, &stmt.key, config) {
            seen_fields.insert((section.to_string(), stmt.key.clone()));
            let new_lines = rewrite_stmt(stmt, &value);
            for slot in &mut replacements[stmt.start..=stmt.end] {
                *slot = Some(Vec::new());
            }
            replacements[stmt.start] = Some(new_lines);
        }
    }

    // Insertion points for missing keys inside sections that already exist:
    // after the last non-blank line before the next section header.
    let mut section_insert: BTreeMap<String, usize> = BTreeMap::new();
    for (header_index, name) in &headers {
        if !known.contains(&name.as_str()) {
            continue;
        }
        section_insert.entry(name.clone()).or_insert_with(|| {
            let next_header = headers
                .iter()
                .find(|(idx, _)| idx > header_index)
                .map(|(idx, _)| *idx)
                .unwrap_or(lines.len());
            let mut last = None;
            let mut j = next_header;
            while j > *header_index + 1 {
                j -= 1;
                if !lines[j].trim().is_empty() {
                    last = Some(j);
                    break;
                }
            }
            last.map(|idx| idx + 1).unwrap_or(header_index + 1)
        });
    }

    let mut insert_before: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for &section in &known {
        if section == "keys" {
            if seen_sections.contains(section) {
                let mut missing = Vec::new();
                for (chord, action) in &config.keys {
                    if !seen_bindings.contains(chord) {
                        missing.push(format!("{} = {}", quote(chord), quote(action)));
                    }
                }
                if !missing.is_empty() {
                    let at = section_insert.get(section).copied().unwrap_or(lines.len());
                    insert_before.entry(at).or_default().extend(missing);
                }
            }
            continue;
        }
        if !seen_sections.contains(section) {
            continue;
        }
        let mut missing = Vec::new();
        for (key, value) in known_fields(section, config) {
            if !seen_fields.contains(&(section.to_string(), key.to_string())) {
                missing.push(format!("{key} = {value}"));
            }
        }
        if !missing.is_empty() {
            let at = section_insert.get(section).copied().unwrap_or(lines.len());
            insert_before.entry(at).or_default().extend(missing);
        }
    }

    let mut out_lines: Vec<String> = Vec::new();
    for idx in 0..=lines.len() {
        if let Some(extra) = insert_before.get(&idx) {
            out_lines.extend(extra.iter().cloned());
        }
        if idx == lines.len() {
            break;
        }
        match &replacements[idx] {
            Some(new_lines) => out_lines.extend(new_lines.iter().cloned()),
            None => out_lines.push(lines[idx].clone()),
        }
    }

    // Append missing known sections in schema order.
    for &section in &known {
        if seen_sections.contains(section)
            || (!CORE_SECTIONS.contains(&section) && known_fields(section, config).is_empty())
        {
            continue;
        }
        if !out_lines.is_empty() && out_lines.last().is_some_and(|line| !line.trim().is_empty()) {
            out_lines.push(String::new());
        }
        out_lines.push(format!("[{section}]"));
        if section == "keys" {
            for (chord, action) in &config.keys {
                out_lines.push(format!("{} = {}", quote(chord), quote(action)));
            }
        } else {
            for (key, value) in known_fields(section, config) {
                out_lines.push(format!("{key} = {value}"));
            }
        }
    }

    let separator = if crlf { "\r\n" } else { "\n" };
    let mut result = out_lines.join(separator);
    if trailing_newline && !result.is_empty() {
        result.push_str(separator);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{
        AddressBarLayout, AddressShows, AppearanceMode, ConfigStore, Density, parse_config,
    };
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(name: &str) -> Self {
            static NEXT_ID: AtomicU64 = AtomicU64::new(0);
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "solene-settings-edit-test-{}-{name}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn file(&self, name: &str) -> PathBuf {
            self.path.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn sample_config() -> Config {
        let mut config = Config::default();
        config.layout.tabs = crate::config::TabsLayout::Horizontal;
        config.layout.sidebar_side = crate::config::SidebarSide::Right;
        config.layout.sidebar_width = 320;
        config.layout.collapsed = true;
        config.layout.frameless = true;
        config.layout.page_card = false;
        config.toolbar.left = vec!["reload".to_string(), "sidebar".to_string()];
        config.toolbar.right = vec!["menu".to_string()];
        config.toolbar.address_bar = AddressBarLayout::Fill;
        config.toolbar.address_shows = AddressShows::Full;
        config.appearance.mode = AppearanceMode::Dark;
        config.appearance.theme = "midnight".to_string();
        config.appearance.density = Density::Compact;
        config.appearance.accent = "ocean".to_string();
        config.search.default = "kagi".to_string();
        config.search.bangs = false;
        config.search.suggestions = true;
        config.keys.clear();
        config
            .keys
            .insert("ctrl+shift+t".to_string(), "tab.reopen".to_string());
        config
            .keys
            .insert("alt+x".to_string(), "tab.close".to_string());
        config
    }

    #[test]
    fn preserves_comments_unknown_keys_and_ordering() {
        let existing = r#"# top comment
[search]
# engine comment
default = "duckduckgo" # inline engine
bangs = true   # keep spacing
suggestions = false
custom_key = "keep me"

# between sections
[appearance]
mode = "light" # mode comment
theme = "neutral"
density = "normal"
accent = "sunset"
mystery = 42

[unknown]
value = "untouched" # unknown section comment
"#;
        let mut config = Config::default();
        config.search.default = "kagi".to_string();
        config.search.bangs = false;
        config.search.suggestions = true;
        config.appearance.mode = AppearanceMode::Dark;
        config.appearance.theme = "midnight".to_string();
        let updated = update_config_text(existing, &config);

        assert!(updated.contains("# top comment"));
        assert!(updated.contains("# engine comment"));
        assert!(updated.contains("# inline engine"));
        assert!(updated.contains("bangs = false   # keep spacing"));
        assert!(updated.contains("suggestions = true"));
        assert!(updated.contains("custom_key = \"keep me\""));
        assert!(updated.contains("# between sections"));
        assert!(updated.contains("mode = \"dark\" # mode comment"));
        assert!(updated.contains("mystery = 42"));
        assert!(updated.contains("[unknown]"));
        assert!(updated.contains("value = \"untouched\" # unknown section comment"));
        // Existing section order and within-section order are preserved.
        let search_pos = updated.find("[search]").unwrap();
        let appearance_pos = updated.find("[appearance]").unwrap();
        let unknown_pos = updated.find("[unknown]").unwrap();
        assert!(search_pos < appearance_pos && appearance_pos < unknown_pos);
        let default_pos = updated.find("default = \"kagi\"").unwrap();
        let bangs_pos = updated.find("bangs = false").unwrap();
        assert!(default_pos < bangs_pos);
        assert!(updated.contains("[layout]"));
        assert!(updated.contains("[toolbar]"));
        assert!(updated.contains("[keys]"));
        // Unknown keys and sections stay and are tolerated by the config parser.
        let reparsed = parse_config(&updated).expect("unknown keys and sections should parse");
        assert_eq!(reparsed, config);
    }

    #[test]
    fn roundtrips_all_fields_and_comments() {
        let existing = r#"# Solene config
[layout]
tabs = "vertical" # tab layout
sidebar_side = "left"
sidebar_width = 200
collapsed = false
frameless = false
page_card = true

[toolbar]
left = ["sidebar", "back", "forward", "reload"]
right = ["extensions", "profile", "menu"]
address_bar = "centered"
address_shows = "host" # host or full

[appearance]
mode = "system"
theme = "neutral"
density = "normal" # size
accent = "sunset"

[search]
default = "duckduckgo"
bangs = true
suggestions = false

[keys]
"ctrl+t" = "tab.new" # new tab
"ctrl+l" = "address.focus"
"ctrl+s" = "sidebar.toggle"
"#;
        let config = sample_config();
        let updated = update_config_text(existing, &config);
        assert_eq!(parse_config(&updated).unwrap(), config);
        assert!(updated.contains("# Solene config"));
        assert!(updated.contains("tabs = \"horizontal\" # tab layout"));
        assert!(updated.contains("address_shows = \"full\" # host or full"));
        assert!(updated.contains("density = \"compact\" # size"));
        assert!(updated.contains("\"ctrl+shift+t\" = \"tab.reopen\""));
        assert!(updated.contains("# new tab"));
        assert!(updated.contains("\"alt+x\" = \"tab.close\""));
        assert!(!updated.contains("\"ctrl+l\""));
        // Update again with a new config: comments survive a second edit too.
        let mut second = config.clone();
        second.layout.sidebar_width = 260;
        second.appearance.accent = "forest".to_string();
        let again = update_config_text(&updated, &second);
        assert_eq!(parse_config(&again).unwrap(), second);
        assert!(again.contains("sidebar_width = 260"));
        assert!(again.contains("# size"));
        assert!(again.contains("# new tab"));
    }

    #[test]
    fn keys_add_remove_and_empty_keys_roundtrip() {
        let existing =
            "[keys]\n# shortcuts\n\"ctrl+t\" = \"tab.new\" # old\n\"alt+q\" = \"window.quit\"\n";
        let mut config = Config::default();
        config.keys.clear();
        config
            .keys
            .insert("ctrl+shift+p".to_string(), "palette.open".to_string());
        let updated = update_config_text(existing, &config);
        assert_eq!(parse_config(&updated).unwrap().keys, config.keys);
        assert!(updated.contains("# shortcuts"));
        assert!(updated.contains("\"ctrl+shift+p\" = \"palette.open\""));
        assert!(!updated.contains("alt+q"));
        // A removed binding's trailing comment is preserved as a comment line.
        assert!(updated.contains("# old"));

        // Empty keys stay explicitly present so reloading does not restore defaults.
        config.keys.clear();
        let empty = update_config_text(&updated, &config);
        assert_eq!(parse_config(&empty).unwrap().keys.len(), 0);
        assert!(empty.contains("[keys]"));
        assert!(empty.contains("# shortcuts"));
    }

    #[test]
    fn missing_sections_and_keys_are_appended() {
        let existing = "# just one section\n[appearance]\nmode = \"dark\" # stay\n";
        let mut config = Config::default();
        config.appearance.mode = AppearanceMode::Dark;
        let updated = update_config_text(existing, &config);
        assert_eq!(parse_config(&updated).unwrap(), config);
        assert!(updated.contains("# just one section"));
        assert!(updated.contains("mode = \"dark\" # stay"));
        for section in CORE_SECTIONS {
            assert!(
                updated.contains(&format!("[{section}]")),
                "missing {section}"
            );
        }
        let empty = update_config_text("", &config);
        assert_eq!(parse_config(&empty).unwrap(), config);
        assert!(empty.ends_with('\n'));
    }

    #[test]
    fn appends_missing_keys_to_existing_sections_before_blank_lines() {
        let existing = "[layout]\n# layout notes\ntabs = \"horizontal\"\n\n[appearance]\ntheme = \"neutral\"\n";
        let config = Config::default();
        let updated = update_config_text(existing, &config);
        assert_eq!(parse_config(&updated).unwrap(), config);
        let layout = updated.find("[layout]").unwrap();
        let notes = updated.find("# layout notes").unwrap();
        let tabs = updated.find("tabs = \"vertical\"").unwrap();
        let appearance = updated.find("[appearance]").unwrap();
        assert!(layout < notes && notes < tabs && tabs < appearance);
        assert!(updated.contains("sidebar_width = 200"));
        assert!(updated.contains("accent = \"sunset\""));
        assert!(updated.contains("[search]"));
        assert!(updated.contains("[keys]"));
    }

    #[test]
    fn multiline_arrays_and_hashes_in_strings_are_preserved() {
        let existing = r#"[toolbar]
left = [
  "sidebar", # first
  "back",
] # end comment
right = ["extensions", "profile", "menu"]
address_bar = "centered"
address_shows = "host"

[appearance]
theme = "neutral"
"#;
        let mut config = Config::default();
        config.toolbar.left = vec!["reload".to_string()];
        config.appearance.theme = "my \"theme\" \\ test".to_string();
        let updated = update_config_text(existing, &config);
        assert!(updated.contains("left = [\"reload\"] # end comment"));
        assert!(updated.contains("# first"));
        assert!(updated.contains("# end comment"));
        assert_eq!(parse_config(&updated).unwrap(), config);
    }

    #[test]
    fn escapes_quotes_and_backslashes_in_generated_strings() {
        let config = Config {
            appearance: crate::config::AppearanceConfig {
                theme: "quote \" and slash \\ and tab\t".to_string(),
                ..Config::default().appearance
            },
            ..Config::default()
        };
        let updated = update_config_text("", &config);
        assert_eq!(
            parse_config(&updated).unwrap().appearance.theme,
            "quote \" and slash \\ and tab\t"
        );
    }

    #[test]
    fn save_config_writes_atomically_preserves_comments_and_updates_store() {
        let dir = TempDir::new("save");
        let path = dir.file("nested/config/solene.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "# my config\n[layout]\nsidebar_width = 240 # keep\n").unwrap();
        let mut store = ConfigStore::new(&path);
        let mut config = store.config().clone();
        config.layout.sidebar_width = 300;
        config.appearance.theme = "midnight".to_string();
        config
            .keys
            .insert("alt+x".to_string(), "tab.close".to_string());
        store.save_config(&config).unwrap();
        assert_eq!(store.config(), &config);
        assert!(store.last_error().is_none());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# my config"));
        assert!(text.contains("sidebar_width = 300 # keep"));
        assert!(text.contains("theme = \"midnight\""));
        assert!(text.contains("\"alt+x\" = \"tab.close\""));
        assert_eq!(parse_config(&text).unwrap(), config);
        // Subsequent reloads see the saved state without parsing again.
        assert_eq!(
            store.reload_if_changed(),
            crate::config::ReloadResult::Unchanged
        );
        assert_eq!(store.reload(), crate::config::ReloadResult::Unchanged);
        // A fresh store reads the same config.
        let fresh = ConfigStore::new(&path);
        assert_eq!(fresh.config(), &config);
        // No temporary files left behind.
        let names: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["solene.toml".to_string()]);
    }

    #[test]
    fn save_config_creates_parent_dirs_and_supports_empty_file() {
        let dir = TempDir::new("create");
        let path = dir.file("a/b/solene.toml");
        let mut store = ConfigStore::new(&path);
        let mut config = Config::default();
        config.appearance.accent = "forest".to_string();
        store.save_config(&config).unwrap();
        assert!(path.exists());
        let fresh = ConfigStore::new(&path);
        assert_eq!(fresh.config(), &config);
        assert_eq!(store.themes_dir(), dir.file("a/b/themes"));
        assert_eq!(store.config_dir(), path.parent().unwrap());
    }

    #[test]
    fn save_config_refuses_invalid_existing_file_without_destroying_it() {
        let dir = TempDir::new("invalid");
        let path = dir.file("solene.toml");
        let original = "# bad file\n[layout]\nsidebar_width = 12 # keep\n";
        std::fs::write(&path, original).unwrap();
        let mut store = ConfigStore::new(&path);
        assert!(store.last_error().is_some());
        let error = store.save_config(&Config::default()).unwrap_err();
        assert_eq!(error.line, Some(3));
        assert!(error.message.contains("invalid"));
        // File is untouched byte for byte.
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        assert!(store.last_error().is_some());

        // Invalid TOML syntax is also refused and preserved.
        let dir = TempDir::new("broken");
        let path = dir.file("solene.toml");
        let original = "[layout\nfoo = 1\n";
        std::fs::write(&path, original).unwrap();
        let mut store = ConfigStore::new(&path);
        assert!(store.save_config(&Config::default()).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    }

    #[test]
    fn update_config_text_keeps_malformed_lines_when_used_directly() {
        let existing = "not valid toml line\n[layout]\nsidebar_width = \"wide\" # fix me\n";
        let config = Config::default();
        let updated = update_config_text(existing, &config);
        assert!(updated.contains("not valid toml line"));
        assert!(updated.contains("sidebar_width = 200 # fix me"));
        assert!(updated.contains("collapsed = false"));
    }

    #[test]
    fn unknown_theme_file_parser_cases() {
        use crate::config::parse_theme_file;
        let valid = r##"
base = "dark"
dark = false
square = false
uppercase_mono = false
grid_lines = false
spacing = 1.2
[colors]
window_bg = "#112233"
accent = "#aabbccdd"
[radii]
radius_card = 12.0
[fonts]
sans = "Inter"
mono = "JetBrains Mono"
"##;
        let parsed = parse_theme_file(valid).unwrap();
        assert_eq!(parsed.base.as_deref(), Some("dark"));
        assert_eq!(parsed.dark, Some(false));
        assert_eq!(parsed.spacing, Some(1.2));
        assert_eq!(
            parsed.colors.get("window_bg").map(String::as_str),
            Some("#112233")
        );
        assert_eq!(
            parsed.colors.get("accent").map(String::as_str),
            Some("#aabbccdd")
        );
        assert_eq!(parsed.radii.get("radius_card"), Some(&12.0));
        assert_eq!(parsed.font_sans.as_deref(), Some("Inter"));
        assert_eq!(parsed.font_mono.as_deref(), Some("JetBrains Mono"));

        let unknown_field = parse_theme_file("[colors]\nwat = \"#ffffff\"\n").unwrap_err();
        assert_eq!(unknown_field.line, Some(2));
        assert!(unknown_field.message.contains("wat"));
        assert!(unknown_field.message.contains("colors"));

        let unknown_section = parse_theme_file("[widgets]\nx = 1\n").unwrap_err();
        assert_eq!(unknown_section.line, Some(1));
        assert!(unknown_section.message.contains("widgets"));

        let bad_color = parse_theme_file("[colors]\ntext = \"red\"\n").unwrap_err();
        assert_eq!(bad_color.line, Some(2));
        assert!(bad_color.message.contains("colors.text"));

        let bad_spacing = parse_theme_file("spacing = 2.0\n").unwrap_err();
        assert_eq!(bad_spacing.line, Some(1));
        assert!(bad_spacing.message.contains("0.8"));
        assert!(bad_spacing.message.contains("1.4"));

        let integer_ok = parse_theme_file("spacing = 1\n[radii]\nradius_card = 8\n").unwrap();
        assert_eq!(integer_ok.spacing, Some(1.0));
        assert_eq!(integer_ok.radii.get("radius_card"), Some(&8.0));

        let bad_radius = parse_theme_file("[radii]\nradius_card = -1.0\n").unwrap_err();
        assert_eq!(bad_radius.line, Some(2));
        assert!(bad_radius.message.contains("radius_card"));

        let bad_base = parse_theme_file("base = \"solarized\"\n").unwrap_err();
        assert_eq!(bad_base.line, Some(1));
        assert!(bad_base.message.contains("solarized"));
    }
    #[test]
    fn empty_known_sections_get_missing_keys_without_duplicating_headers() {
        let dir = TempDir::new("empty-sections");
        let path = dir.file("solene.toml");
        std::fs::write(
            &path,
            "# keep\n[appearance]\n# appearance comment\n[keys]\n# keys comment\n",
        )
        .unwrap();
        let mut store = ConfigStore::new(&path);
        assert!(store.last_error().is_none());
        let mut config = store.config().clone();
        config.appearance.theme = "midnight".to_string();
        config
            .keys
            .insert("alt+x".to_string(), "tab.close".to_string());
        store.save_config(&config).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches("[appearance]").count(), 1, "{text}");
        assert_eq!(text.matches("[keys]").count(), 1, "{text}");
        assert!(text.contains("# keep"));
        assert!(text.contains("# appearance comment"));
        assert!(text.contains("# keys comment"));
        let parsed = parse_config(&text).unwrap();
        assert_eq!(parsed, config);
        assert_eq!(parsed.appearance.theme, "midnight");
        assert_eq!(
            parsed.keys.get("alt+x").map(String::as_str),
            Some("tab.close")
        );
    }
}
