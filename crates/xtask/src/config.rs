use crate::sha256::{Sha256, to_hex};
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

const KEY_PREFIX: &[u8] = b"solene-engine-key-v1\n";
const KEY_FILES: [&str; 3] = [
    "engine/pin.toml",
    "engine/build-sdk.sh",
    "engine/fix-sdk-headers.sh",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub version: String,
    pub commit: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    pub commit: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checksum {
    pub sha256: String,
    pub filename: String,
}

pub fn default_repo_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("crates/xtask must live under the repository root")
        .to_path_buf()
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return &line[..index];
        }
    }
    line
}

fn parse_string_value(raw: &str) -> Result<String, String> {
    let value = raw.trim();
    if value.len() < 2 || !value.starts_with('"') || !value.ends_with('"') {
        return Err(format!("expected a quoted string, found `{value}`"));
    }
    let inner = &value[1..value.len() - 1];
    let mut result = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => result.push('"'),
                Some('\\') => result.push('\\'),
                Some('n') => result.push('\n'),
                Some('t') => result.push('\t'),
                Some(other) => {
                    result.push('\\');
                    result.push(other);
                }
                None => return Err("unterminated escape in string".to_string()),
            }
        } else {
            result.push(ch);
        }
    }
    Ok(result)
}

pub fn parse_pin(text: &str) -> Result<Pin, String> {
    let mut section = String::new();
    let mut version = None;
    let mut commit = None;

    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let Some((name, _)) = rest.split_once(']') else {
                return Err(format!("line {line_number}: malformed section header"));
            };
            section = name.trim().to_string();
            continue;
        }
        if section != "engine" {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key != "version" && key != "commit" {
            continue;
        }
        let parsed =
            parse_string_value(value).map_err(|error| format!("line {line_number}: {error}"))?;
        match key {
            "version" => version = Some(parsed),
            "commit" => commit = Some(parsed),
            _ => {}
        }
    }

    let version = version.ok_or_else(|| "missing [engine].version".to_string())?;
    let commit = commit.ok_or_else(|| "missing [engine].commit".to_string())?;
    if version.is_empty() {
        return Err("[engine].version must not be empty".to_string());
    }
    if commit.is_empty() {
        return Err("[engine].commit must not be empty".to_string());
    }
    Ok(Pin { version, commit })
}

pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let mut version = None;
    let mut commit = None;
    let mut key = None;
    let mut top_level = true;

    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = strip_toml_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            top_level = false;
            continue;
        }
        if !top_level {
            continue;
        }
        let Some((key_name, value)) = line.split_once('=') else {
            return Err(format!("line {line_number}: expected key = value"));
        };
        let key_name = key_name.trim();
        if !matches!(key_name, "version" | "commit" | "key") {
            continue;
        }
        let parsed =
            parse_string_value(value).map_err(|error| format!("line {line_number}: {error}"))?;
        match key_name {
            "version" => version = Some(parsed),
            "commit" => commit = Some(parsed),
            "key" => key = Some(parsed),
            _ => {}
        }
    }

    let version = version.ok_or_else(|| "missing version".to_string())?;
    let commit = commit.ok_or_else(|| "missing commit".to_string())?;
    let key = key.ok_or_else(|| "missing key".to_string())?;
    if version.is_empty() || commit.is_empty() || key.is_empty() {
        return Err("version, commit and key must not be empty".to_string());
    }
    Ok(Manifest {
        version,
        commit,
        key,
    })
}

pub fn parse_checksum(text: &str) -> Result<Checksum, String> {
    let mut lines = text.lines().filter(|line| !line.trim().is_empty());
    let Some(first) = lines.next() else {
        return Err("checksum file is empty".to_string());
    };
    if lines.next().is_some() {
        return Err("checksum file must contain exactly one non-empty line".to_string());
    }

    let line = first.trim();
    let Some((hash, rest)) = line.split_once(|ch: char| ch.is_ascii_whitespace()) else {
        return Err("expected `<sha256>  <filename>`".to_string());
    };
    if hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!("invalid SHA-256 digest `{hash}`"));
    }
    let rest = rest.trim_start();
    let filename = rest.strip_prefix('*').unwrap_or(rest);
    if filename.is_empty() {
        return Err("missing filename after SHA-256 digest".to_string());
    }
    Ok(Checksum {
        sha256: hash.to_ascii_lowercase(),
        filename: filename.to_string(),
    })
}

fn hash_file_entry(hasher: &mut Sha256, path: &Path, relative_bytes: &[u8]) -> Result<(), String> {
    hasher.update(b"file ");
    hasher.update(relative_bytes);
    hasher.update(b"\n");

    let mut file =
        File::open(path).map_err(|error| format!("failed to open {}: {error}", path.display()))?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("failed to read {}: {error}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    hasher.update(b"\0");
    Ok(())
}

fn collect_patch_files(
    dir: &Path,
    root: &Path,
    out: &mut Vec<(Vec<u8>, PathBuf)>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|error| format!("failed to read directory {}: {error}", dir.display()))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("failed to read entry in {}: {error}", dir.display()))?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("failed to inspect {}: {error}", path.display()))?;
        let file_type = metadata.file_type();
        if file_type.is_dir() {
            collect_patch_files(&path, root, out)?;
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| format!("failed to relativize {}: {error}", path.display()))?;
            out.push((relative.as_os_str().as_bytes().to_vec(), path));
        }
    }
    Ok(())
}

pub fn compute_engine_key(root: &Path) -> Result<String, String> {
    let mut hasher = Sha256::new();
    hasher.update(KEY_PREFIX);

    for relative in KEY_FILES {
        let path = root.join(relative);
        hash_file_entry(&mut hasher, &path, relative.as_bytes())?;
    }

    let patches_dir = root.join("engine/patches");
    match fs::symlink_metadata(&patches_dir) {
        Ok(metadata) if metadata.file_type().is_dir() => {
            let mut files = Vec::new();
            collect_patch_files(&patches_dir, root, &mut files)?;
            files.sort_by(|left, right| left.0.cmp(&right.0));
            for (relative_bytes, path) in files {
                hash_file_entry(&mut hasher, &path, &relative_bytes)?;
            }
        }
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "failed to inspect {}: {error}",
                patches_dir.display()
            ));
        }
    }

    Ok(to_hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, write_file, write_str};
    use std::process::Command;

    const FIXTURE_KEY: &str = "3bc3233e14eb6910ada893ea51cf854205f80f01f47abfd3b06072f10b795ed9";

    #[test]
    fn parses_pin() {
        let pin = parse_pin(
            r#"
            [engine]
            name = "ladybird"
            version = "2026.52.0" # comment
            commit = "839165a3e293f736395ac4268ce3c5ea1f489e99"
            source_url = "https://example.invalid/ladybird.git"

            [build]
            version = "ignored"
            cmake_build_type = "Release"
            flags = [
                "A=ON",
                "B=OFF",
            ]
            "#,
        )
        .unwrap();
        assert_eq!(pin.version, "2026.52.0");
        assert_eq!(pin.commit, "839165a3e293f736395ac4268ce3c5ea1f489e99");
    }

    #[test]
    fn rejects_pin_missing_fields() {
        let error = parse_pin("[engine]\nversion = \"1\"\n").unwrap_err();
        assert!(error.contains("[engine].commit"), "{error}");
        let error = parse_pin("[build]\nversion = \"1\"\n").unwrap_err();
        assert!(error.contains("version"), "{error}");
    }

    #[test]
    fn parses_manifest() {
        let manifest =
            parse_manifest("version = \"1.2.3\"\ncommit = \"abc\"\nkey = \"deadbeef\"\n").unwrap();
        assert_eq!(
            manifest,
            Manifest {
                version: "1.2.3".to_string(),
                commit: "abc".to_string(),
                key: "deadbeef".to_string(),
            }
        );
        let error = parse_manifest("version = \"1\"\ncommit = \"abc\"\n").unwrap_err();
        assert!(error.contains("missing key"), "{error}");
    }

    #[test]
    fn parses_checksum() {
        let checksum = parse_checksum(
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  file.tar.zst\n",
        )
        .unwrap();
        assert_eq!(
            checksum.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(checksum.filename, "file.tar.zst");

        let binary_style = parse_checksum(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad *file.tar.zst\n",
        )
        .unwrap();
        assert_eq!(binary_style.filename, "file.tar.zst");

        assert!(parse_checksum("").is_err());
        assert!(parse_checksum("abcd  file.tar.zst\n").is_err());
        assert!(
            parse_checksum("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n")
                .is_err()
        );
        assert!(parse_checksum(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a\nba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  b\n"
        )
        .is_err());
    }

    #[test]
    fn computes_expected_key_for_fixture() {
        let temp = TempDir::new();
        let root = temp.path();
        write_str(&root.join("engine/pin.toml"), "version = \"test\"\n");
        write_str(&root.join("engine/build-sdk.sh"), "#!/bin/sh\necho build\n");
        write_str(&root.join("engine/fix-sdk-headers.sh"), "echo fix\n");
        write_file(&root.join("engine/patches/.gitkeep"), b"");
        write_str(&root.join("engine/patches/a.patch"), "A\n");
        write_str(&root.join("engine/patches/b.patch"), "B\n");
        write_str(&root.join("engine/patches/sub/c.patch"), "C\n");

        assert_eq!(compute_engine_key(root).unwrap(), FIXTURE_KEY);
    }

    #[test]
    fn patch_order_is_bytewise() {
        let temp = TempDir::new();
        let root = temp.path();
        write_file(&root.join("engine/pin.toml"), b"");
        write_file(&root.join("engine/build-sdk.sh"), b"");
        write_file(&root.join("engine/fix-sdk-headers.sh"), b"");
        // Created out of bytewise order; `Z.patch` (0x5A) sorts before `a.patch` (0x61).
        write_file(&root.join("engine/patches/a.patch"), b"2");
        write_file(&root.join("engine/patches/Z.patch"), b"1");
        assert_eq!(
            compute_engine_key(root).unwrap(),
            "63884970c7b4c3c15fef7c26770fe4819c1eb54ee31f34237cc4d55c13e2928c"
        );
    }

    #[test]
    fn engine_key_matches_build_script() {
        let root = default_repo_root();
        let computed = compute_engine_key(&root).unwrap();
        let output = Command::new("bash")
            .arg(root.join("engine/build-sdk.sh"))
            .arg("key")
            .current_dir(&root)
            .output()
            .expect("failed to run engine/build-sdk.sh key");
        assert!(
            output.status.success(),
            "build-sdk.sh key failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let script_key = String::from_utf8(output.stdout).unwrap();
        assert_eq!(computed, script_key.trim());
    }
}
