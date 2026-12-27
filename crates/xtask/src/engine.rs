use crate::config::{Manifest, Pin, compute_engine_key, parse_checksum, parse_manifest, parse_pin};
use crate::sha256::digest_file_hex;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ESTIMATED_LOCAL_BUILD_BYTES: u64 = 40 * 1024 * 1024 * 1024;

const REQUIRED_DIRS: [&str; 5] = ["bin", "lib", "libexec", "include", "share/Lagom"];

pub fn sdk_cache_dir(home: &Path, key: &str) -> PathBuf {
    home.join(".cache").join("solene").join("engine").join(key)
}

pub fn tarball_filename(key: &str) -> String {
    format!("solene-engine-{key}-linux-x86_64.tar.zst")
}

pub fn tarball_url(key: &str) -> String {
    format!(
        "https://github.com/WavestormSoftware/Solene/releases/download/engine-sdk/{}",
        tarball_filename(key)
    )
}

pub fn checksum_path(root: &Path, key: &str) -> PathBuf {
    root.join("engine")
        .join("checksums")
        .join(format!("{key}.sha256"))
}

pub fn validate_sdk_dir(dir: &Path, expected_key: &str) -> Result<Manifest, String> {
    if !dir.exists() {
        return Err(format!("{} does not exist", dir.display()));
    }
    if !dir.is_dir() {
        return Err(format!("{} is not a directory", dir.display()));
    }
    for relative in REQUIRED_DIRS {
        let path = dir.join(relative);
        if !path.is_dir() {
            return Err(format!("missing directory `{relative}`"));
        }
    }
    let flags_path = dir.join("engine-flags.cmake");
    if !flags_path.is_file() {
        return Err("missing file `engine-flags.cmake`".to_string());
    }
    let manifest_path = dir.join("manifest.toml");
    let manifest_text = fs::read_to_string(&manifest_path).map_err(|error| {
        format!(
            "missing or unreadable manifest.toml in {}: {error}",
            dir.display()
        )
    })?;
    let manifest = parse_manifest(&manifest_text)
        .map_err(|error| format!("invalid manifest.toml in {}: {error}", dir.display()))?;
    if manifest.key != expected_key {
        return Err(format!(
            "manifest key `{}` does not match expected key `{expected_key}`",
            manifest.key
        ));
    }
    Ok(manifest)
}

#[derive(Debug, Clone)]
pub struct CacheReport {
    pub present: bool,
    pub complete: bool,
    pub matches_pin: bool,
    pub detail: Option<String>,
    pub manifest: Option<Manifest>,
}

pub fn inspect_cache(cache_dir: &Path, expected_key: &str, pin: &Pin) -> CacheReport {
    if !cache_dir.exists() {
        return CacheReport {
            present: false,
            complete: false,
            matches_pin: false,
            detail: None,
            manifest: None,
        };
    }
    match validate_sdk_dir(cache_dir, expected_key) {
        Ok(manifest) => {
            let matches_pin = manifest.version == pin.version && manifest.commit == pin.commit;
            CacheReport {
                present: true,
                complete: true,
                matches_pin,
                detail: None,
                manifest: Some(manifest),
            }
        }
        Err(error) => CacheReport {
            present: true,
            complete: false,
            matches_pin: false,
            detail: Some(error),
            manifest: None,
        },
    }
}

#[derive(Debug, Clone)]
pub struct EngineStatus {
    pub pin: Pin,
    pub key: String,
    pub cache_dir: PathBuf,
    pub cache_present: bool,
    pub cache_complete: bool,
    pub cache_matches_pin: bool,
    pub cache_detail: Option<String>,
    pub cache_manifest: Option<Manifest>,
    pub checksum_path: PathBuf,
    pub checksum_present: bool,
}

pub fn collect_status(root: &Path, home: &Path) -> Result<EngineStatus, String> {
    let pin_path = root.join("engine/pin.toml");
    let pin_text = fs::read_to_string(&pin_path)
        .map_err(|error| format!("failed to read {}: {error}", pin_path.display()))?;
    let pin = parse_pin(&pin_text).map_err(|error| format!("{}: {error}", pin_path.display()))?;
    let key = compute_engine_key(root)?;
    let cache_dir = sdk_cache_dir(home, &key);
    let report = inspect_cache(&cache_dir, &key, &pin);
    let checksum_file = checksum_path(root, &key);
    let checksum_present = checksum_file.is_file();

    Ok(EngineStatus {
        pin,
        key,
        cache_dir,
        cache_present: report.present,
        cache_complete: report.complete,
        cache_matches_pin: report.matches_pin,
        cache_detail: report.detail,
        cache_manifest: report.manifest,
        checksum_path: checksum_file,
        checksum_present,
    })
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

pub fn format_status(status: &EngineStatus) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "pin version: {}", status.pin.version);
    let _ = writeln!(out, "pin commit: {}", status.pin.commit);
    let _ = writeln!(out, "engine key: {}", status.key);
    let _ = writeln!(out, "cache directory: {}", status.cache_dir.display());
    let _ = writeln!(out, "cache present: {}", yes_no(status.cache_present));
    let _ = writeln!(out, "cache complete: {}", yes_no(status.cache_complete));
    let _ = writeln!(
        out,
        "cache matches pin: {}",
        yes_no(status.cache_matches_pin)
    );
    if let Some(detail) = &status.cache_detail {
        let _ = writeln!(out, "cache detail: {detail}");
    }
    if let Some(manifest) = &status.cache_manifest {
        let _ = writeln!(
            out,
            "cache manifest: version {}, commit {}",
            manifest.version, manifest.commit
        );
    }
    let _ = writeln!(
        out,
        "committed checksum: {} ({})",
        status.checksum_path.display(),
        if status.checksum_present {
            "present"
        } else {
            "missing"
        }
    );
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchOutcome {
    AlreadyCached,
    Fetched,
}

pub fn fetch_sdk_with<D, E>(
    root: &Path,
    key: &str,
    cache_dir: &Path,
    download: D,
    extract: E,
) -> Result<FetchOutcome, String>
where
    D: FnOnce(&str, &Path) -> Result<(), String>,
    E: FnOnce(&Path, &Path) -> Result<(), String>,
{
    if validate_sdk_dir(cache_dir, key).is_ok() {
        return Ok(FetchOutcome::AlreadyCached);
    }

    let filename = tarball_filename(key);
    let checksum_file = checksum_path(root, key);
    let checksum_text = match fs::read_to_string(&checksum_file) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(format!(
                "committed checksum is missing: {} (expected sha256sum file for `{filename}`)",
                checksum_file.display()
            ));
        }
        Err(error) => {
            return Err(format!(
                "failed to read committed checksum {}: {error}",
                checksum_file.display()
            ));
        }
    };
    let checksum = parse_checksum(&checksum_text).map_err(|error| {
        format!(
            "invalid committed checksum {}: {error}",
            checksum_file.display()
        )
    })?;
    if checksum.filename != filename {
        return Err(format!(
            "committed checksum {} names `{}`, expected `{filename}`",
            checksum_file.display(),
            checksum.filename
        ));
    }

    let parent = cache_dir
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| {
        format!(
            "failed to create cache directory {}: {error}",
            parent.display()
        )
    })?;
    let work_dir = create_unique_dir(parent, &format!(".solene-engine-{key}-work"))?;

    let result = (|| -> Result<FetchOutcome, String> {
        let archive_path = work_dir.join(&filename);
        let staging_dir = work_dir.join("sdk");
        let url = tarball_url(key);
        download(&url, &archive_path)?;

        let actual = digest_file_hex(&archive_path).map_err(|error| {
            format!(
                "failed to hash downloaded archive {}: {error}",
                archive_path.display()
            )
        })?;
        if actual != checksum.sha256 {
            return Err(format!(
                "checksum mismatch for `{filename}`: expected {}, got {actual}",
                checksum.sha256
            ));
        }

        fs::create_dir(&staging_dir).map_err(|error| {
            format!(
                "failed to create staging directory {}: {error}",
                staging_dir.display()
            )
        })?;
        extract(&archive_path, &staging_dir)?;
        validate_sdk_dir(&staging_dir, key)
            .map_err(|error| format!("downloaded SDK failed validation: {error}"))?;

        if cache_dir.exists() {
            let old_cache = work_dir.join("old-sdk");
            fs::rename(cache_dir, &old_cache).map_err(|error| {
                format!(
                    "failed to move existing cache {} aside: {error}",
                    cache_dir.display()
                )
            })?;
            if let Err(error) = fs::rename(&staging_dir, cache_dir) {
                let _ = fs::rename(&old_cache, cache_dir);
                return Err(format!(
                    "failed to install SDK into {}: {error}",
                    cache_dir.display()
                ));
            }
        } else {
            fs::rename(&staging_dir, cache_dir).map_err(|error| {
                format!(
                    "failed to install SDK into {}: {error}",
                    cache_dir.display()
                )
            })?;
        }
        Ok(FetchOutcome::Fetched)
    })();

    let _ = fs::remove_dir_all(&work_dir);
    result
}

fn create_unique_dir(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    for attempt in 0..1000 {
        let path = parent.join(format!("{prefix}-{pid}-{nanos}-{attempt}"));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "failed to create temporary directory {}: {error}",
                    path.display()
                ));
            }
        }
    }
    Err(format!(
        "failed to create a unique temporary directory in {}",
        parent.display()
    ))
}

fn exit_description(status: ExitStatus) -> String {
    status.code().map_or_else(
        || "terminated by signal".to_string(),
        |code| format!("exit status {code}"),
    )
}

pub fn curl_download(url: &str, dest: &Path) -> Result<(), String> {
    let status = Command::new("curl")
        .arg("--fail")
        .arg("--location")
        .arg("--show-error")
        .arg("--output")
        .arg(dest)
        .arg("--")
        .arg(url)
        .status()
        .map_err(|error| format!("failed to run curl: {error}"))?;
    if !status.success() {
        return Err(format!(
            "curl failed to download {url} ({})",
            exit_description(status)
        ));
    }
    Ok(())
}

pub fn tar_extract(archive: &Path, dest: &Path) -> Result<(), String> {
    let status = Command::new("tar")
        .arg("--zstd")
        .arg("--no-same-owner")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|error| format!("failed to run tar: {error}"))?;
    if !status.success() {
        return Err(format!(
            "tar failed to extract {} ({})",
            archive.display(),
            exit_description(status)
        ));
    }
    Ok(())
}

pub fn fetch_sdk(root: &Path, key: &str, cache_dir: &Path) -> Result<FetchOutcome, String> {
    fetch_sdk_with(root, key, cache_dir, curl_download, tar_extract)
}

pub fn run_build_script(root: &Path, args: &[&str]) -> Result<(), String> {
    let status = Command::new("bash")
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|error| format!("failed to run bash: {error}"))?;
    if !status.success() {
        return Err(format!(
            "local engine build failed ({})",
            exit_description(status)
        ));
    }
    Ok(())
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = 1024 * KIB;
    const GIB: u64 = 1024 * MIB;
    if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

fn existing_ancestor(path: &Path) -> Option<PathBuf> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let mut current = Some(absolute.as_path());
    while let Some(candidate) = current {
        if candidate.exists() {
            return Some(candidate.to_path_buf());
        }
        current = candidate.parent();
    }
    None
}

pub fn free_disk_bytes(path: &Path) -> Option<u64> {
    let probe = existing_ancestor(path)?;
    let output = Command::new("df")
        .arg("-B1")
        .arg("--output=avail")
        .arg("--")
        .arg(&probe)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .filter_map(|line| line.trim().parse::<u64>().ok())
        .next_back()
}

pub fn engine_work_dir(root: &Path, env_work: Option<&OsStr>) -> PathBuf {
    match env_work {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => root.join(".engine-work"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildDecision {
    Cancelled,
    Started,
}

pub fn parse_confirmation(answer: &str) -> bool {
    matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

pub fn run_engine_build_prompt<R, W, F>(
    root: &Path,
    work_dir: &Path,
    free_bytes: Option<u64>,
    input: &mut R,
    output: &mut W,
    run_script: F,
) -> Result<BuildDecision, String>
where
    R: BufRead,
    W: Write,
    F: FnOnce(&Path, &[&str]) -> Result<(), String>,
{
    let mut prompt = String::new();
    prompt.push_str(
        "warning: `cargo xtask engine build` compiles Ladybird locally instead of using the CI-built SDK.\n",
    );
    prompt.push_str("This is the local fallback and can take a long time.\n");
    prompt.push_str(&format!(
        "estimated disk space needed: {} (plus vcpkg source and compiler caches)\n",
        format_bytes(ESTIMATED_LOCAL_BUILD_BYTES)
    ));
    prompt.push_str(&format!("work directory: {}\n", work_dir.display()));
    match free_bytes {
        Some(bytes) => prompt.push_str(&format!(
            "free disk space on work filesystem: {}\n",
            format_bytes(bytes)
        )),
        None => prompt.push_str("free disk space on work filesystem: unknown\n"),
    }
    prompt.push_str("Proceed with the local build? [y/N]: ");

    output
        .write_all(prompt.as_bytes())
        .and_then(|()| output.flush())
        .map_err(|error| format!("failed to write prompt: {error}"))?;

    let mut answer = String::new();
    let read = input
        .read_line(&mut answer)
        .map_err(|error| format!("failed to read confirmation: {error}"))?;
    let confirmed = read > 0 && parse_confirmation(&answer);
    if !confirmed {
        writeln!(output, "Aborted: local Ladybird build was not started.")
            .map_err(|error| format!("failed to write response: {error}"))?;
        output
            .flush()
            .map_err(|error| format!("failed to flush response: {error}"))?;
        return Ok(BuildDecision::Cancelled);
    }

    writeln!(output, "==> Running `bash engine/build-sdk.sh all`")
        .and_then(|()| output.flush())
        .map_err(|error| format!("failed to write response: {error}"))?;
    run_script(root, &["engine/build-sdk.sh", "all"])?;
    Ok(BuildDecision::Started)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Pin, compute_engine_key};
    use crate::sha256::digest_hex;
    use crate::test_support::{
        TempDir, create_engine_root, create_sdk_layout, write_file, write_str,
    };
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::io::Cursor;

    fn test_key() -> String {
        "a".repeat(64)
    }

    fn test_pin() -> Pin {
        Pin {
            version: "2026.52.0".to_string(),
            commit: "839165a3e293f736395ac4268ce3c5ea1f489e99".to_string(),
        }
    }

    #[test]
    fn cache_paths_and_urls_match_contract() {
        let key = "0123456789abcdef";
        assert_eq!(
            sdk_cache_dir(Path::new("/home/tester"), key),
            Path::new("/home/tester/.cache/solene/engine/0123456789abcdef")
        );
        assert_eq!(
            tarball_filename(key),
            "solene-engine-0123456789abcdef-linux-x86_64.tar.zst"
        );
        assert_eq!(
            tarball_url(key),
            "https://github.com/WavestormSoftware/Solene/releases/download/engine-sdk/solene-engine-0123456789abcdef-linux-x86_64.tar.zst"
        );
        assert_eq!(
            checksum_path(Path::new("/repo"), key),
            Path::new("/repo/engine/checksums/0123456789abcdef.sha256")
        );
    }

    #[test]
    fn validates_sdk_layout_and_manifest_key() {
        let temp = TempDir::new();
        let key = test_key();
        let dir = temp.join("sdk");
        create_sdk_layout(&dir, "2026.52.0", "commit", &key);
        let manifest = validate_sdk_dir(&dir, &key).unwrap();
        assert_eq!(manifest.key, key);

        assert!(validate_sdk_dir(&temp.join("missing"), &key).is_err());
        assert!(validate_sdk_dir(&dir, &"b".repeat(64)).is_err());

        fs::remove_dir_all(dir.join("share/Lagom")).unwrap();
        let error = validate_sdk_dir(&dir, &key).unwrap_err();
        assert!(error.contains("share/Lagom"), "{error}");
    }

    #[test]
    fn inspect_cache_reports_missing_incomplete_and_matching() {
        let temp = TempDir::new();
        let key = test_key();
        let pin = test_pin();
        let cache_dir = temp.join("cache");

        let report = inspect_cache(&cache_dir, &key, &pin);
        assert!(!report.present && !report.complete && !report.matches_pin);

        fs::create_dir_all(cache_dir.join("bin")).unwrap();
        let report = inspect_cache(&cache_dir, &key, &pin);
        assert!(report.present && !report.complete && !report.matches_pin);
        assert!(report.detail.is_some());

        create_sdk_layout(&cache_dir, &pin.version, &pin.commit, &key);
        let report = inspect_cache(&cache_dir, &key, &pin);
        assert!(report.present && report.complete && report.matches_pin);
        assert_eq!(report.manifest.unwrap().key, key);

        create_sdk_layout(&cache_dir, "other", &pin.commit, &key);
        let report = inspect_cache(&cache_dir, &key, &pin);
        assert!(report.present && report.complete && !report.matches_pin);
    }

    #[test]
    fn status_reports_real_state_without_network() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let home = temp.join("home");
        create_engine_root(&root, "2026.52.0", "abc123");
        let key = compute_engine_key(&root).unwrap();

        let status = collect_status(&root, &home).unwrap();
        assert_eq!(status.pin.version, "2026.52.0");
        assert_eq!(status.pin.commit, "abc123");
        assert_eq!(status.key, key);
        assert_eq!(status.cache_dir, sdk_cache_dir(&home, &key));
        assert!(!status.cache_present);
        assert!(!status.cache_complete);
        assert!(!status.cache_matches_pin);
        assert!(!status.checksum_present);
        let text = format_status(&status);
        for expected in [
            "pin version: 2026.52.0",
            "pin commit: abc123",
            &format!("engine key: {key}"),
            "cache present: no",
            "cache complete: no",
            "cache matches pin: no",
            "missing",
        ] {
            assert!(text.contains(expected), "missing `{expected}` in:\n{text}");
        }

        create_sdk_layout(&status.cache_dir, "2026.52.0", "abc123", &key);
        write_str(
            &checksum_path(&root, &key),
            &format!("{}  {}\n", "0".repeat(64), tarball_filename(&key)),
        );
        let status = collect_status(&root, &home).unwrap();
        assert!(status.cache_present);
        assert!(status.cache_complete);
        assert!(status.cache_matches_pin);
        assert!(status.checksum_present);
        let text = format_status(&status);
        assert!(text.contains("cache present: yes"));
        assert!(text.contains("cache complete: yes"));
        assert!(text.contains("cache matches pin: yes"));
        assert!(text.contains("(present)"));
    }

    #[test]
    fn fetch_fails_clearly_when_checksum_is_missing() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let key = test_key();
        let cache_dir = temp.join("cache/solene/engine").join(&key);
        let downloaded = Cell::new(false);

        let error = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |_, _| {
                downloaded.set(true);
                Err("download must not run".to_string())
            },
            |_, _| Err("extract must not run".to_string()),
        )
        .unwrap_err();
        assert!(error.contains("committed checksum is missing"), "{error}");
        assert!(!downloaded.get());
        assert!(!cache_dir.exists());
    }

    #[test]
    fn fetch_rejects_malformed_and_mismatched_checksum_files() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let key = test_key();
        let cache_dir = temp.join("cache").join(&key);
        write_str(&checksum_path(&root, &key), "not-a-checksum\n");

        let error = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |_, _| Err("download must not run".to_string()),
            |_, _| Err("extract must not run".to_string()),
        )
        .unwrap_err();
        assert!(error.contains("invalid committed checksum"), "{error}");

        write_str(
            &checksum_path(&root, &key),
            &format!("{}  wrong-name.tar.zst\n", "0".repeat(64)),
        );
        let error = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |_, _| Err("download must not run".to_string()),
            |_, _| Err("extract must not run".to_string()),
        )
        .unwrap_err();
        assert!(error.contains("expected"), "{error}");
    }

    #[test]
    fn fetch_checks_checksum_before_extracting() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let key = test_key();
        let cache_dir = temp.join("cache/solene/engine").join(&key);
        write_str(
            &checksum_path(&root, &key),
            &format!("{}  {}\n", digest_hex(b"abc"), tarball_filename(&key)),
        );
        let extracted = Cell::new(false);

        let error = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |url, dest| {
                assert!(url.ends_with(&tarball_filename(&key)));
                fs::write(dest, b"abd").map_err(|error| error.to_string())
            },
            |_, _| {
                extracted.set(true);
                Err("extract must not run".to_string())
            },
        )
        .unwrap_err();
        assert!(error.contains("checksum mismatch"), "{error}");
        assert!(!extracted.get());
        assert!(!cache_dir.exists());
        let parent = cache_dir.parent().unwrap();
        assert_eq!(fs::read_dir(parent).unwrap().count(), 0);
    }

    #[test]
    fn fetch_installs_then_is_a_noop() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let key = test_key();
        let cache_dir = temp.join("cache/solene/engine").join(&key);
        write_str(
            &checksum_path(&root, &key),
            &format!("{}  {}\n", digest_hex(b"abc"), tarball_filename(&key)),
        );

        let outcome = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |url, dest| {
                assert_eq!(url, tarball_url(&key));
                fs::write(dest, b"abc").map_err(|error| error.to_string())
            },
            |archive, staging| {
                assert!(archive.is_file());
                assert!(staging.is_dir());
                create_sdk_layout(staging, "2026.52.0", "commit", &key);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(outcome, FetchOutcome::Fetched);
        let manifest = validate_sdk_dir(&cache_dir, &key).unwrap();
        assert_eq!(manifest.key, key);
        let parent = cache_dir.parent().unwrap();
        let entries: Vec<_> = fs::read_dir(parent)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(entries, vec![std::ffi::OsString::from(&key)]);

        let outcome = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |_, _| panic!("download must not run for a cached SDK"),
            |_, _| panic!("extract must not run for a cached SDK"),
        )
        .unwrap();
        assert_eq!(outcome, FetchOutcome::AlreadyCached);
    }

    #[test]
    fn fetch_replaces_partial_or_corrupt_cache() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let key = test_key();
        let cache_dir = temp.join("cache/solene/engine").join(&key);
        write_file(&cache_dir.join("leftover.txt"), b"old");
        write_str(&cache_dir.join("manifest.toml"), "key = \"wrong\"\n");
        write_str(
            &checksum_path(&root, &key),
            &format!("{}  {}\n", digest_hex(b"abc"), tarball_filename(&key)),
        );

        let outcome = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |_, dest| fs::write(dest, b"abc").map_err(|error| error.to_string()),
            |_, staging| {
                create_sdk_layout(staging, "2026.52.0", "commit", &key);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(outcome, FetchOutcome::Fetched);
        assert!(!cache_dir.join("leftover.txt").exists());
        validate_sdk_dir(&cache_dir, &key).unwrap();
    }

    #[test]
    fn fetch_rejects_invalid_extracted_sdk_without_replacing_cache() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let key = test_key();
        let cache_dir = temp.join("cache/solene/engine").join(&key);
        write_file(&cache_dir.join("old-marker"), b"old");
        write_str(
            &checksum_path(&root, &key),
            &format!("{}  {}\n", digest_hex(b"abc"), tarball_filename(&key)),
        );

        let error = fetch_sdk_with(
            &root,
            &key,
            &cache_dir,
            |_, dest| fs::write(dest, b"abc").map_err(|error| error.to_string()),
            |_, staging| {
                create_sdk_layout(staging, "2026.52.0", "commit", &"b".repeat(64));
                Ok(())
            },
        )
        .unwrap_err();
        assert!(error.contains("failed validation"), "{error}");
        assert!(cache_dir.join("old-marker").is_file());
    }

    #[test]
    fn build_prompt_defaults_to_no_and_never_runs_script() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let work_dir = root.join(".engine-work");
        let called = Cell::new(false);

        for input_text in ["", "\n", "n\n", "no\n", "maybe\n"] {
            called.set(false);
            let mut input = Cursor::new(input_text.as_bytes());
            let mut output = Vec::new();
            let decision = run_engine_build_prompt(
                &root,
                &work_dir,
                Some(100 * 1024 * 1024 * 1024),
                &mut input,
                &mut output,
                |_, _| {
                    called.set(true);
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(decision, BuildDecision::Cancelled, "input {input_text:?}");
            assert!(!called.get(), "input {input_text:?} must not run script");
            let text = String::from_utf8(output).unwrap();
            assert!(text.contains("compiles Ladybird locally"), "{text}");
            assert!(
                text.contains("estimated disk space needed: 40.0 GiB"),
                "{text}"
            );
            assert!(
                text.contains("free disk space on work filesystem: 100.0 GiB"),
                "{text}"
            );
            assert!(text.contains("[y/N]"), "{text}");
            assert!(text.contains("Aborted"), "{text}");
        }
    }

    #[test]
    fn build_prompt_runs_script_only_on_explicit_yes() {
        let temp = TempDir::new();
        let root = temp.join("repo");
        let work_dir = root.join(".engine-work");
        let invocation = RefCell::new(Vec::<(PathBuf, Vec<String>)>::new());

        for input_text in ["y\n", "YES\n", "  yes  \n"] {
            invocation.borrow_mut().clear();
            let mut input = Cursor::new(input_text.as_bytes());
            let mut output = Vec::new();
            let decision = run_engine_build_prompt(
                &root,
                &work_dir,
                None,
                &mut input,
                &mut output,
                |script_root, args| {
                    invocation.borrow_mut().push((
                        script_root.to_path_buf(),
                        args.iter().map(|arg| (*arg).to_string()).collect(),
                    ));
                    Ok(())
                },
            )
            .unwrap();
            assert_eq!(decision, BuildDecision::Started);
            let recorded = invocation.borrow().clone();
            assert_eq!(recorded.len(), 1);
            assert_eq!(recorded[0].0, root);
            assert_eq!(recorded[0].1, vec!["engine/build-sdk.sh", "all"]);
            let text = String::from_utf8(output).unwrap();
            assert!(text.contains("unknown"), "{text}");
            assert!(
                text.contains("Running `bash engine/build-sdk.sh all`"),
                "{text}"
            );
        }
    }

    #[test]
    fn work_dir_and_byte_formatting() {
        let root = Path::new("/repo");
        assert_eq!(engine_work_dir(root, None), Path::new("/repo/.engine-work"));
        assert_eq!(
            engine_work_dir(root, Some(OsStr::new(""))),
            Path::new("/repo/.engine-work")
        );
        assert_eq!(
            engine_work_dir(root, Some(OsStr::new("/tmp/engine-work"))),
            Path::new("/tmp/engine-work")
        );
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1536), "1.5 KiB");
        assert_eq!(format_bytes(2 * 1024 * 1024), "2.0 MiB");
        assert_eq!(format_bytes(ESTIMATED_LOCAL_BUILD_BYTES), "40.0 GiB");
    }

    #[test]
    fn confirmation_parser_accepts_only_explicit_yes() {
        for input in ["y", "Y", "yes", "YES", " yes \n"] {
            assert!(parse_confirmation(input), "{input:?}");
        }
        for input in ["", "n", "no", "yep", "true", "1", "ye"] {
            assert!(!parse_confirmation(input), "{input:?}");
        }
    }
}
