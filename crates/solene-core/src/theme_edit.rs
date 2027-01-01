//! Writes a theme file the way [`crate::parse_theme_file`] reads it, keeping
//! the comments and the order of a file somebody wrote by hand.

use std::collections::BTreeMap;

use crate::config::{ThemeFileConfig, parse_theme_file};
use crate::settings_edit::{
    ScanState, find_key_equals, parse_key_token, parse_section_header, quote, scan_value_line,
};

/// The tables of a theme file, in the order they are written. The first one
/// has no header.
const TABLES: [&str; 4] = ["", "colors", "radii", "fonts"];

fn number(value: f32) -> String {
    // Two decimals: nothing in a theme needs more, and 1.1_f32 is not 1.1.
    let value = (f64::from(value) * 100.0).round() / 100.0;
    format!("{value:?}")
}

/// Every value the theme sets, by table.
fn values(theme: &ThemeFileConfig) -> BTreeMap<(&'static str, String), String> {
    let mut all = BTreeMap::new();
    let mut put = |table, key: &str, value: Option<String>| {
        if let Some(value) = value {
            all.insert((table, key.to_string()), value);
        }
    };
    put("", "base", theme.base.as_deref().map(quote));
    for (key, flag) in [
        ("dark", theme.dark),
        ("square", theme.square),
        ("uppercase_mono", theme.uppercase_mono),
        ("grid_lines", theme.grid_lines),
    ] {
        put("", key, flag.map(|on| on.to_string()));
    }
    put("", "spacing", theme.spacing.map(number));
    put("", "transparency", theme.transparency.map(number));
    for (key, color) in &theme.colors {
        put("colors", key, Some(quote(color)));
    }
    for (key, radius) in &theme.radii {
        put("radii", key, Some(number(*radius)));
    }
    put("fonts", "sans", theme.font_sans.as_deref().map(quote));
    put("fonts", "mono", theme.font_mono.as_deref().map(quote));
    all
}

/// Update `existing` so that it parses to `theme`. A file with a layout this
/// can't edit line by line, such as inline tables, is written anew.
pub fn update_theme_text(existing: &str, theme: &ThemeFileConfig) -> String {
    let fresh = edit("", theme);
    let wanted = parse_theme_file(&fresh);
    let edited = edit(existing, theme);
    if wanted.is_ok() && parse_theme_file(&edited) == wanted {
        edited
    } else {
        fresh
    }
}

fn edit(existing: &str, theme: &ThemeFileConfig) -> String {
    let mut left = values(theme);
    let mut blocks: Vec<(String, Vec<String>)> = vec![(String::new(), Vec::new())];
    for line in existing.lines() {
        if let Some(table) = parse_section_header(line) {
            blocks.push((table, vec![line.to_string()]));
            continue;
        }
        let Some((table, lines)) = blocks.last_mut() else {
            continue;
        };
        let known = TABLES.iter().find(|name| *name == table);
        let key = find_key_equals(line)
            .and_then(|(at, token)| Some((at, parse_key_token(&token)?)))
            .zip(known);
        let Some(((at, key), table)) = key else {
            lines.push(line.to_string());
            continue;
        };
        let comment = scan_value_line(&mut ScanState::default(), line, at + 1);
        match left.remove(&(*table, key)) {
            Some(value) => {
                let note = comment.map_or(String::new(), |from| format!(" {}", &line[from..]));
                lines.push(format!("{} {value}{note}", &line[..=at]));
            }
            // The value goes, the words next to it stay.
            None => lines.extend(comment.map(|from| line[from..].to_string())),
        }
    }
    for table in TABLES {
        let new: Vec<String> = left
            .iter()
            .filter(|((name, _), _)| *name == table)
            .map(|((_, key), value)| format!("{key} = {value}"))
            .collect();
        if new.is_empty() {
            continue;
        }
        if let Some((_, lines)) = blocks.iter_mut().find(|(name, _)| name == table) {
            let end = lines
                .iter()
                .rposition(|line| !line.trim().is_empty())
                .map_or(0, |last| last + 1);
            lines.splice(end..end, new);
        } else {
            let last = blocks.iter().rev().find_map(|(_, lines)| lines.last());
            let apart = last.is_some_and(|line| !line.trim().is_empty());
            let mut lines = vec![String::new(); usize::from(apart)];
            lines.push(format!("[{table}]"));
            lines.extend(new);
            blocks.push((table.to_string(), lines));
        }
    }
    let out: Vec<String> = blocks.into_iter().flat_map(|(_, lines)| lines).collect();
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> ThemeFileConfig {
        ThemeFileConfig {
            base: Some("dark".into()),
            dark: Some(true),
            square: Some(false),
            uppercase_mono: Some(true),
            grid_lines: Some(true),
            spacing: Some(1.1),
            transparency: Some(35.0),
            colors: [("accent", "#ff2e88"), ("divider", "#ffffff17")]
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .into(),
            radii: [("radius_card".to_string(), 12.0)].into(),
            font_sans: Some("Say \"hi\"".into()),
            font_mono: Some("JetBrains Mono".into()),
        }
    }

    #[test]
    fn what_is_written_reads_back() {
        for theme in [ThemeFileConfig::default(), full()] {
            let text = update_theme_text("", &theme);
            assert_eq!(parse_theme_file(&text).unwrap(), theme, "{text}");
            // Writing it again changes nothing.
            assert_eq!(update_theme_text(&text, &theme), text);
        }
    }

    #[test]
    fn comments_and_order_stay() {
        let old = "# mine\nspacing = 1.2 # airy\n\n[fonts]\nsans = \"Inter\"\n\n# loud\n[colors]\naccent = \"#112233\" # #hash\ntext = \"#ffffff\" # bye\n";
        let mut theme = parse_theme_file(old).unwrap();
        theme.spacing = Some(0.9);
        theme.colors.remove("text");
        theme.colors.insert("accent".into(), "#445566".to_string());
        theme.radii.insert("radius_tab".into(), 3.0);
        let new = update_theme_text(old, &theme);
        assert_eq!(parse_theme_file(&new).unwrap(), theme);
        assert_eq!(
            new,
            "# mine\nspacing = 0.9 # airy\n\n[fonts]\nsans = \"Inter\"\n\n# loud\n[colors]\naccent = \"#445566\" # #hash\n# bye\n\n[radii]\nradius_tab = 3.0\n"
        );
    }

    #[test]
    fn a_file_with_inline_tables_is_written_anew() {
        for old in [
            "colors = { accent = \"#112233\" }\n",
            "colors.accent = \"#112233\"\n",
        ] {
            let mut theme = parse_theme_file(old).unwrap();
            theme.colors.insert("text".into(), "#000000".to_string());
            let new = update_theme_text(old, &theme);
            assert_eq!(parse_theme_file(&new).unwrap(), theme, "{new}");
        }
    }
}
