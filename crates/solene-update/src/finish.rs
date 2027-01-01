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
                // The installer starts Solene, which finds these in its surroundings.
                command.envs(kept_variables(std::env::args().skip(1)));
                command.env_remove("SOLENE_URL");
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

/// The same as [`kept_arguments`], for a program that starts Solene itself.
fn kept_variables(arguments: impl Iterator<Item = String>) -> Vec<(&'static str, String)> {
    let mut kept = kept_arguments(arguments).into_iter().skip(1);
    let mut found = Vec::new();
    while let Some(argument) = kept.next() {
        let (name, value) = match argument.split_once('=') {
            Some((name, value)) => (name.to_string(), Some(value.to_string())),
            None => (argument, kept.next()),
        };
        let Some(value) = value else { break };
        let full = |path: String| {
            std::path::absolute(&path).map_or(path, |path| path.display().to_string())
        };
        found.push(match name.as_str() {
            "--profile-dir" => ("SOLENE_PROFILE", full(value)),
            "--config" => ("SOLENE_CONFIG", full(value)),
            _ => ("SOLENE_THEME", value),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_keeps_the_profile_and_not_the_page() {
        let given = "--url https://a.org --profile-dir /p --config=/c https://b.org --private";
        let kept = kept_arguments(given.split(' ').map(str::to_string));
        assert_eq!(kept, ["--restarted", "--profile-dir", "/p", "--config=/c"]);
        let (profile, config) = (
            std::path::absolute("/p").unwrap(),
            std::path::absolute("/c").unwrap(),
        );
        let variables = [
            ("SOLENE_PROFILE", profile.display().to_string()),
            ("SOLENE_CONFIG", config.display().to_string()),
        ];
        assert_eq!(
            kept_variables(given.split(' ').map(str::to_string)),
            variables
        );
    }
}
