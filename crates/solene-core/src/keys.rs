//! Keyboard shortcuts: parsing, defaults, and the user's `[keys]` table.
//!
//! `[keys]` maps a chord to an action. An entry there always wins over a
//! default; `"ctrl+m" = "none"` switches a default off.

use std::collections::BTreeMap;

use crate::actions::ACTIONS;
use crate::config::Config;

pub const UNBOUND: &str = "none";

const NAMED_KEYS: &[(&str, &str)] = &[
    ("tab", "Tab"),
    ("enter", "Enter"),
    ("escape", "Esc"),
    ("backspace", "Backspace"),
    ("delete", "Delete"),
    ("insert", "Insert"),
    ("home", "Home"),
    ("end", "End"),
    ("pageup", "Page Up"),
    ("pagedown", "Page Down"),
    ("left", "Left"),
    ("right", "Right"),
    ("up", "Up"),
    ("down", "Down"),
    ("space", "Space"),
];

fn is_function_key(key: &str) -> bool {
    key.strip_prefix('f').is_some_and(|rest| {
        !rest.starts_with('0') && rest.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
    })
}

/// Validate a chord and return its canonical form: lower case, modifiers in the
/// order ctrl, alt, shift.
pub fn parse_chord(input: &str) -> Result<String, String> {
    let raw = input.trim().to_ascii_lowercase();
    // `+` separates and is a key itself: `ctrl++`.
    let (modifiers, key) = match raw.strip_suffix('+') {
        Some("") => ("", "+"),
        Some(rest) => match rest.strip_suffix('+') {
            Some(modifiers) => (modifiers, "+"),
            None => return Err("Add a key after the modifiers.".into()),
        },
        None => raw.rsplit_once('+').unwrap_or(("", raw.as_str())),
    };
    let (mut ctrl, mut alt, mut shift) = (false, false, false);
    for part in modifiers.split('+').filter(|_| !modifiers.is_empty()) {
        let slot = match part {
            "ctrl" | "cmd" | "mod" => &mut ctrl,
            "alt" => &mut alt,
            "shift" => &mut shift,
            other => {
                return Err(format!(
                    "“{other}” isn't a modifier. Use Ctrl, Alt or Shift."
                ));
            }
        };
        if std::mem::replace(slot, true) {
            return Err(format!("“{part}” is in there twice."));
        }
    }
    if key.is_empty() || matches!(key, "ctrl" | "alt" | "shift") {
        return Err("Add a key after the modifiers.".into());
    }
    let printable = key.len() == 1 && key.as_bytes()[0].is_ascii_graphic();
    if !printable && !is_function_key(key) && !NAMED_KEYS.iter().any(|(name, _)| *name == key) {
        return Err(format!("“{key}” isn't a key Solene knows."));
    }
    let mut chord = String::new();
    for (on, name) in [(ctrl, "ctrl+"), (alt, "alt+"), (shift, "shift+")] {
        if on {
            chord.push_str(name);
        }
    }
    chord.push_str(key);
    Ok(chord)
}

/// Whether a chord may be bound. Keys that type or move the caret need Ctrl or
/// Alt, otherwise they would stop working in every text field.
pub fn bindable(chord: &str) -> Result<(), String> {
    let key = chord.rsplit('+').next().unwrap_or(chord);
    if chord.starts_with("ctrl+") || chord.starts_with("alt+") || is_function_key(key) {
        return Ok(());
    }
    if key == "escape" && chord != "escape" {
        return Ok(());
    }
    Err("Add Ctrl or Alt, or use a function key.".into())
}

pub fn chord_label(chord: &str) -> String {
    let (modifiers, key) = match chord.strip_suffix('+') {
        Some(rest) => (rest.trim_end_matches('+'), "+"),
        None => chord.rsplit_once('+').unwrap_or(("", chord)),
    };
    let mut label = String::new();
    for part in modifiers.split('+').filter(|part| !part.is_empty()) {
        label.push_str(match part {
            "ctrl" => "Ctrl+",
            "alt" => "Alt+",
            "shift" => "Shift+",
            other => other,
        });
    }
    match NAMED_KEYS.iter().find(|(name, _)| *name == key) {
        Some((_, text)) => label.push_str(text),
        None => label.push_str(&key.to_ascii_uppercase()),
    }
    label
}

/// Every chord with the action it runs.
pub fn bindings(config: &Config) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = ACTIONS
        .iter()
        .flat_map(|spec| {
            spec.default_chords
                .iter()
                .map(|chord| (chord.to_string(), spec.id.to_string()))
        })
        .collect();
    for (chord, action) in &config.keys {
        let Ok(chord) = parse_chord(chord) else {
            continue;
        };
        if action == UNBOUND || action.is_empty() {
            map.remove(&chord);
        } else {
            map.insert(chord, action.clone());
        }
    }
    map
}

/// The action a pressed chord runs. `+` and `-` come in with Shift on some
/// layouts and without it on others.
pub fn action_for(config: &Config, chord: &str) -> Option<String> {
    let map = bindings(config);
    let action = map.get(chord).or_else(|| {
        map.get(match chord {
            "ctrl+shift+=" | "ctrl+shift++" | "ctrl++" => "ctrl+=",
            "ctrl+shift+-" | "ctrl+_" | "ctrl+shift+_" => "ctrl+-",
            _ => return None,
        })
    })?;
    (action != UNBOUND).then(|| action.clone())
}

/// Chords for one action: the user's own first, then defaults in their listed
/// order. The first one is shown in menus and tooltips.
pub fn chords_for(config: &Config, action: &str) -> Vec<String> {
    let map = bindings(config);
    let defaults = crate::actions::default_chords(action);
    let mut chords: Vec<String> = map
        .into_iter()
        .filter(|(_, owner)| owner == action)
        .map(|(chord, _)| chord)
        .collect();
    chords.sort_by_key(|chord| {
        defaults
            .iter()
            .position(|default| default == chord)
            .map_or(0, |at| at + 1)
    });
    chords
}

pub fn shortcut(config: &Config, action: &str) -> Option<String> {
    chords_for(config, action)
        .first()
        .map(|chord| chord_label(chord))
}

fn remove_chord(config: &mut Config, chord: &str) {
    config
        .keys
        .retain(|key, _| parse_chord(key).as_deref() != Ok(chord));
}

fn default_owner(chord: &str) -> Option<&'static str> {
    ACTIONS
        .iter()
        .find(|spec| spec.default_chords.contains(&chord))
        .map(|spec| spec.id)
}

/// Bind `chord` to `action`, taking it from any other action.
pub fn bind(config: &mut Config, chord: &str, action: &str) {
    remove_chord(config, chord);
    if default_owner(chord) != Some(action) {
        config.keys.insert(chord.to_string(), action.to_string());
    }
}

pub fn unbind(config: &mut Config, chord: &str) {
    remove_chord(config, chord);
    if default_owner(chord).is_some() {
        config.keys.insert(chord.to_string(), UNBOUND.to_string());
    }
}

/// Give one action its default shortcuts back.
pub fn reset_action(config: &mut Config, action: &str) {
    let defaults = crate::actions::default_chords(action);
    config.keys.retain(|key, owner| {
        owner != action && !parse_chord(key).is_ok_and(|chord| defaults.contains(&chord.as_str()))
    });
}

pub fn is_changed(config: &Config, action: &str) -> bool {
    let mut now = chords_for(config, action);
    let mut defaults: Vec<String> = crate::actions::default_chords(action)
        .iter()
        .map(|chord| chord.to_string())
        .collect();
    now.sort();
    defaults.sort();
    now != defaults
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_parse_to_one_form_and_read_well() {
        for (input, chord, label) in [
            ("Ctrl+T", "ctrl+t", "Ctrl+T"),
            ("shift+ctrl+t", "ctrl+shift+t", "Ctrl+Shift+T"),
            ("ctrl++", "ctrl++", "Ctrl++"),
            ("ctrl+shift++", "ctrl+shift++", "Ctrl+Shift++"),
            ("f11", "f11", "F11"),
            ("ctrl+,", "ctrl+,", "Ctrl+,"),
            ("alt+left", "alt+left", "Alt+Left"),
            (
                "ctrl+shift+pagedown",
                "ctrl+shift+pagedown",
                "Ctrl+Shift+Page Down",
            ),
        ] {
            assert_eq!(parse_chord(input).as_deref(), Ok(chord));
            assert_eq!(chord_label(chord), label);
        }
        for bad in [
            "",
            "ctrl+",
            "ctrl",
            "ctrl+ctrl+a",
            "hyper+a",
            "f0",
            "f25",
            "ctrl+foo",
            "ctrl+é",
        ] {
            assert!(parse_chord(bad).is_err(), "{bad} parsed");
        }
    }

    #[test]
    fn every_default_is_canonical_and_bindable() {
        for spec in ACTIONS {
            for chord in spec.default_chords {
                assert_eq!(parse_chord(chord).as_deref(), Ok(*chord), "{}", spec.id);
                assert_eq!(bindable(chord), Ok(()), "{}", spec.id);
            }
        }
        assert!(bindable("a").is_err() && bindable("shift+a").is_err());
        assert!(bindable("escape").is_err() && bindable("enter").is_err());
    }

    #[test]
    fn user_keys_win_can_unbind_and_reset() {
        let mut config = Config::default();
        assert_eq!(chords_for(&config, "page.reload"), ["ctrl+r", "f5"]);
        bind(&mut config, "ctrl+r", "tab.new");
        assert_eq!(chords_for(&config, "page.reload"), ["f5"]);
        assert_eq!(shortcut(&config, "tab.new").as_deref(), Some("Ctrl+R"));
        unbind(&mut config, "ctrl+t");
        assert_eq!(chords_for(&config, "tab.new"), ["ctrl+r"]);
        assert!(is_changed(&config, "tab.new") && is_changed(&config, "page.reload"));
        reset_action(&mut config, "page.reload");
        reset_action(&mut config, "tab.new");
        assert_eq!(config.keys, Config::default().keys);
        assert!(!is_changed(&config, "tab.new"));
    }

    #[test]
    fn older_config_files_keep_their_shortcuts() {
        let config = crate::config::parse_config(
            "[keys]\n\"Ctrl+S\" = \"sidebar.toggle\"\n\"ctrl+t\" = \"tab.new\"\n",
        )
        .unwrap();
        assert_eq!(
            shortcut(&config, "sidebar.toggle").as_deref(),
            Some("Ctrl+S")
        );
        assert!(chords_for(&config, "page.save").is_empty());
    }
}
