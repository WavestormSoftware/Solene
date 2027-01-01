use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckStep {
    pub label: &'static str,
    pub args: &'static [&'static str],
}

pub const CHECK_STEPS: [CheckStep; 3] = [
    CheckStep {
        label: "cargo fmt --all -- --check",
        args: &["fmt", "--all", "--", "--check"],
    },
    CheckStep {
        label: "cargo clippy --workspace --all-targets -- -D warnings",
        args: &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    },
    CheckStep {
        label: "cargo test --workspace",
        args: &["test", "--workspace"],
    },
];

fn exit_description(status: ExitStatus) -> String {
    status.code().map_or_else(
        || "terminated by signal".to_string(),
        |code| format!("exit status {code}"),
    )
}

pub fn run_check_with<F>(root: &Path, mut run_step: F) -> Result<(), String>
where
    F: FnMut(&CheckStep, &Path) -> Result<(), String>,
{
    for step in &CHECK_STEPS {
        run_step(step, root).map_err(|error| format!("{} failed: {error}", step.label))?;
    }
    Ok(())
}

pub fn run_check(root: &Path) -> Result<(), String> {
    run_check_with(root, |step, repo_root| {
        println!("==> {}", step.label);
        let status = Command::new("cargo")
            .args(step.args)
            .current_dir(repo_root)
            .status()
            .map_err(|error| format!("failed to run cargo: {error}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(exit_description(status))
        }
    })?;
    println!("==> repository boundary, code-safety and notice checks");
    run_repo_checks(root)
}

const FORBIDDEN_REFERENCE_WORDS: [&str; 2] = [concat!("ela", "ris"), concat!("ra", "vel")];

fn text_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // A worktree is another checkout and has its own check.
        if matches!(
            name.as_ref(),
            ".git"
                | "target"
                | ".engine-work"
                | ".scratch"
                | "reference"
                | "solene-logos"
                | "worktrees"
        ) {
            continue;
        }
        if path.is_dir() {
            text_files_under(&path, out);
        } else if path.is_file() {
            if matches!(name.as_ref(), "plan.md" | "kickoff.md") {
                continue;
            }
            out.push(path);
        }
    }
}

fn check_forbidden_reference_names(root: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    text_files_under(root, &mut files);
    for path in files {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if bytes.len() > 4 * 1024 * 1024 || bytes.contains(&0) {
            continue;
        }
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let lower = text.to_ascii_lowercase();
        for word in FORBIDDEN_REFERENCE_WORDS {
            if let Some(index) = lower.find(word) {
                let line = text[..index].bytes().filter(|byte| *byte == b'\n').count() + 1;
                return Err(format!(
                    "forbidden source reference name in {}:{line}",
                    path.strip_prefix(root).unwrap_or(&path).display()
                ));
            }
        }
    }
    Ok(())
}

fn check_dependency_lines(
    manifest: &Path,
    forbidden: &[&str],
    require_default_features_false: Option<&str>,
) -> Result<(), String> {
    let text = fs::read_to_string(manifest)
        .map_err(|error| format!("cannot read {}: {error}", manifest.display()))?;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((name, _)) = trimmed.split_once('=') else {
            continue;
        };
        let name = name.trim().trim_matches('"');
        if forbidden.contains(&name) {
            return Err(format!(
                "{} depends on forbidden crate `{name}`",
                manifest.display()
            ));
        }
        if require_default_features_false == Some(name)
            && !trimmed.contains("default-features = false")
        {
            return Err(format!(
                "{} must depend on `{name}` with default-features = false",
                manifest.display()
            ));
        }
    }
    Ok(())
}

fn check_ui_sees_only_trait(root: &Path) -> Result<(), String> {
    let ui = root.join("crates/solene-ui");
    let mut files = Vec::new();
    text_files_under(&ui, &mut files);
    let forbidden_tokens = [
        "MockEngine",
        "RealEngine",
        "solene_engine::mock",
        "solene_engine::real",
    ];
    for path in files {
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for token in forbidden_tokens {
            if text.contains(token) {
                return Err(format!(
                    "solene-ui must see only the Engine trait; found `{token}` in {}",
                    path.strip_prefix(root).unwrap_or(&path).display()
                ));
            }
        }
    }
    Ok(())
}

fn check_no_unsafe_in_safe_crates(root: &Path) -> Result<(), String> {
    let keyword = concat!("un", "safe");
    for crate_name in [
        "solene-core",
        "solene-services",
        "solene-store",
        "solene-ui",
        "solene-update",
        "xtask",
    ] {
        let dir = root.join("crates").join(crate_name);
        let mut files = Vec::new();
        text_files_under(&dir, &mut files);
        for path in files {
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            for (index, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if code
                    .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                    .any(|word| word == keyword)
                {
                    return Err(format!(
                        "{keyword} is not allowed in {crate_name}: {}:{}",
                        path.strip_prefix(root).unwrap_or(&path).display(),
                        index + 1
                    ));
                }
            }
        }
    }
    Ok(())
}

pub fn run_repo_checks(root: &Path) -> Result<(), String> {
    check_forbidden_reference_names(root)?;
    crate::agents::check(root)?;
    crate::protocol::check(root)?;

    let core_manifest = root.join("crates/solene-core/Cargo.toml");
    check_dependency_lines(&core_manifest, &["rune", "rune-kit", "solene-engine"], None)?;
    let mut core_files = Vec::new();
    text_files_under(&root.join("crates/solene-core"), &mut core_files);
    for path in core_files {
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_default();
        if text.contains("rune::") || text.contains("solene_engine::") {
            return Err(format!(
                "solene-core must not depend on Rune or the engine: {}",
                path.strip_prefix(root).unwrap_or(&path).display()
            ));
        }
    }

    let services_manifest = root.join("crates/solene-services/Cargo.toml");
    check_dependency_lines(
        &services_manifest,
        &["rune", "rune-kit", "solene-engine"],
        None,
    )?;

    let ui_manifest = root.join("crates/solene-ui/Cargo.toml");
    check_dependency_lines(&ui_manifest, &["bridge"], Some("solene-engine"))?;
    check_ui_sees_only_trait(root)?;
    check_no_unsafe_in_safe_crates(root)?;

    let notices = root.join("THIRD_PARTY_NOTICES.md");
    let notices_text = fs::read_to_string(&notices)
        .map_err(|error| format!("missing THIRD_PARTY_NOTICES.md: {error}"))?;
    if notices_text.trim().is_empty() {
        return Err("THIRD_PARTY_NOTICES.md is empty".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "solene-xtask-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn check_steps_match_contract_and_do_not_recurse() {
        let labels: Vec<_> = CHECK_STEPS.iter().map(|step| step.label).collect();
        assert_eq!(
            labels,
            vec![
                "cargo fmt --all -- --check",
                "cargo clippy --workspace --all-targets -- -D warnings",
                "cargo test --workspace",
            ]
        );
        for step in CHECK_STEPS {
            assert!(!step.args.contains(&"xtask"));
            assert!(!step.args.contains(&"check"));
        }
    }

    #[test]
    fn stops_at_first_failing_step() {
        let root = Path::new("/repo");
        let seen = RefCell::new(Vec::new());
        let error = run_check_with(root, |step, current_root| {
            assert_eq!(current_root, root);
            seen.borrow_mut().push(step.label);
            if seen.borrow().len() == 2 {
                Err("simulated failure".to_string())
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(error.contains("cargo clippy"), "{error}");
        assert!(error.contains("simulated failure"), "{error}");
        assert_eq!(seen.borrow().len(), 2);
    }

    #[test]
    fn succeeds_when_all_steps_pass() {
        let root = Path::new("/repo");
        let count = RefCell::new(0);
        run_check_with(root, |_, _| {
            *count.borrow_mut() += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(*count.borrow(), CHECK_STEPS.len());
    }

    #[test]
    fn reports_forbidden_reference_names() {
        let root = temp_dir("forbidden");
        fs::write(
            root.join("bad.rs"),
            format!("const X: &str = \"{}\";\n", FORBIDDEN_REFERENCE_WORDS[0]),
        )
        .unwrap();
        let error = check_forbidden_reference_names(&root).unwrap_err();
        assert!(error.contains("forbidden source reference name"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn core_boundary_rejects_engine_dependency() {
        let root = temp_dir("boundary");
        fs::create_dir_all(root.join("crates/solene-core/src")).unwrap();
        fs::write(
            root.join("crates/solene-core/Cargo.toml"),
            "[package]\nname = \"solene-core\"\n[dependencies]\nsolene-engine = { path = \"../solene-engine\" }\n",
        )
        .unwrap();
        let error = check_dependency_lines(
            &root.join("crates/solene-core/Cargo.toml"),
            &["solene-engine"],
            None,
        )
        .unwrap_err();
        assert!(error.contains("solene-engine"));
        fs::remove_dir_all(root).unwrap();
    }
}
