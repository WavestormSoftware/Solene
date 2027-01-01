use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

/// What is left to do once Solene is gone.
#[derive(Debug, Default)]
struct Left {
    /// Waits with replacing the files until no Solene runs.
    installer: Option<PathBuf>,
    /// Start this again.
    restart: Option<PathBuf>,
}

static LEFT: Mutex<Left> = Mutex::new(Left {
    installer: None,
    restart: None,
});

/// Says what [`finish`] has to do. `None` keeps what was said before.
pub fn after_quit(installer: Option<PathBuf>, restart: Option<PathBuf>) {
    let mut left = LEFT.lock().unwrap_or_else(PoisonError::into_inner);
    left.installer = installer.or_else(|| left.installer.take());
    left.restart = restart.or_else(|| left.restart.take());
}

/// Call this last, when the engine has stopped and the profile is free.
pub fn finish() {
    let left = std::mem::take(&mut *LEFT.lock().unwrap_or_else(PoisonError::into_inner));
    let mut command = match (left.installer, left.restart) {
        (None, None) => return,
        (None, Some(program)) => {
            let mut command = Command::new(program);
            command.args(kept_arguments(std::env::args().skip(1)));
            command.env_remove("SOLENE_URL");
            command
        }
        (Some(installer), restart) => {
            let mut command = Command::new(installer);
            command.arg("/S");
            if restart.is_some() {
                command.arg("/RESTART");
            }
            command
        }
    };
    if let Err(error) = command.stdin(Stdio::null()).spawn() {
        eprintln!("solene: the update could not go on: {error}");
    }
}

/// Which profile and settings to use, but not the page that Solene was started
/// for: the session already has it.
fn kept_arguments(mut arguments: impl Iterator<Item = String>) -> Vec<String> {
    let mut kept = vec!["--restarted".to_string()];
    while let Some(argument) = arguments.next() {
        let name = argument.split('=').next().unwrap_or_default();
        if !["--profile-dir", "--config", "--theme-name"].contains(&name) {
            continue;
        }
        let value = (!argument.contains('=')).then(|| arguments.next());
        kept.push(argument);
        kept.extend(value.flatten());
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_keeps_the_profile_and_not_the_page() {
        let given = "--url https://a.org --profile-dir /p --config=/c https://b.org --private";
        let kept = kept_arguments(given.split(' ').map(str::to_string));
        assert_eq!(kept, ["--restarted", "--profile-dir", "/p", "--config=/c"]);
    }
}
