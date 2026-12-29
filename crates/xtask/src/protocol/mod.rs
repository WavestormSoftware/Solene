//! `cargo xtask protocol`: both sides of the bridge protocol from one schema.

mod cpp;
mod rust;
mod schema;

use std::fs;
use std::path::Path;

const SCHEMA: &str = "bridge/protocol.schema";
const HINT: &str = "run `cargo xtask protocol` to regenerate it";
const NOTE: &str =
    "// Generated from bridge/protocol.schema by `cargo xtask protocol`. Do not edit.\n";

fn generated_files(root: &Path) -> Result<Vec<(&'static str, String)>, String> {
    let text = fs::read_to_string(root.join(SCHEMA))
        .map_err(|error| format!("cannot read {SCHEMA}: {error}"))?;
    let schema = schema::parse(&text)?;
    Ok(vec![
        (
            "crates/solene-engine/src/protocol.rs",
            rust::render(&schema)?,
        ),
        ("bridge/src/protocol.h", cpp::render_header(&schema)),
        ("bridge/src/protocol.cpp", cpp::render_source(&schema)),
    ])
}

pub fn write(root: &Path) -> Result<(), String> {
    for (path, text) in generated_files(root)? {
        let target = root.join(path);
        if fs::read_to_string(&target).ok().as_ref() == Some(&text) {
            continue;
        }
        fs::write(target, text).map_err(|error| format!("cannot write {path}: {error}"))?;
        println!("wrote {path}");
    }
    Ok(())
}

pub fn check(root: &Path) -> Result<(), String> {
    for (path, text) in generated_files(root)? {
        if fs::read_to_string(root.join(path)).ok().as_ref() != Some(&text) {
            return Err(format!("{path} is out of date; {HINT}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_repository_is_in_step() {
        super::check(&crate::config::default_repo_root()).unwrap();
    }
}
