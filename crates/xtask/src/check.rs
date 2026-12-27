use std::path::Path;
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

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
}
