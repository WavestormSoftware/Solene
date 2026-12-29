mod agents;
mod check;
mod config;
mod engine;
mod protocol;
mod sha256;
#[cfg(test)]
mod test_support;

use crate::check::run_check;
use crate::config::{compute_engine_key, default_repo_root};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

const USAGE: &str = "\
usage:
  cargo xtask engine status
  cargo xtask engine fetch
  cargo xtask engine build
  cargo xtask dev [--mock] [-- <app args>...]
  cargo xtask check
  cargo xtask agents
  cargo xtask protocol
";

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    EngineStatus,
    EngineFetch,
    EngineBuild,
    Dev { mock: bool, args: Vec<String> },
    Check,
    Agents,
    Protocol,
    Help,
}

fn parse_args(args: &[String]) -> Result<Command, String> {
    match args {
        [flag] if matches!(flag.as_str(), "-h" | "--help" | "help") => Ok(Command::Help),
        [group, action] if group == "engine" => match action.as_str() {
            "status" => Ok(Command::EngineStatus),
            "fetch" => Ok(Command::EngineFetch),
            "build" => Ok(Command::EngineBuild),
            other => Err(format!("unknown engine command `{other}`")),
        },
        [group, rest @ ..] if group == "dev" => {
            if rest
                .iter()
                .any(|arg| matches!(arg.as_str(), "-h" | "--help" | "help"))
            {
                return Ok(Command::Help);
            }
            let mut has_mock = false;
            let mut forwarded = Vec::new();
            for arg in rest {
                if arg == "--mock" {
                    has_mock = true;
                } else {
                    forwarded.push(arg.clone());
                }
            }
            Ok(Command::Dev {
                mock: has_mock,
                args: forwarded,
            })
        }
        [command] if command == "check" => Ok(Command::Check),
        [command] if command == "agents" => Ok(Command::Agents),
        [command] if command == "protocol" => Ok(Command::Protocol),
        [] => Err("missing command".to_string()),
        _ => Err(format!("unknown command: {}", args.join(" "))),
    }
}

fn home_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| "HOME is not set; cannot locate the engine SDK cache".to_string())?;
    if home.is_empty() {
        return Err("HOME is empty; cannot locate the engine SDK cache".to_string());
    }
    Ok(PathBuf::from(home))
}

fn execute(command: Command) -> Result<(), String> {
    let root = default_repo_root();
    match command {
        Command::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Command::Check => run_check(&root),
        Command::Agents => agents::write(&root),
        Command::Protocol => protocol::write(&root),
        Command::EngineStatus => {
            let home = home_dir()?;
            let status = engine::collect_status(&root, &home)?;
            print!("{}", engine::format_status(&status));
            Ok(())
        }
        Command::EngineFetch => {
            let home = home_dir()?;
            let key = compute_engine_key(&root)?;
            let cache_dir = engine::sdk_cache_dir(&home, &key);
            let outcome = engine::fetch_sdk(&root, &key, &cache_dir)?;
            match outcome {
                engine::FetchOutcome::AlreadyCached => {
                    println!("engine SDK already cached: {}", cache_dir.display());
                }
                engine::FetchOutcome::Fetched => {
                    println!("engine SDK fetched: {}", cache_dir.display());
                }
            }
            Ok(())
        }
        Command::EngineBuild => engine_build(&root),
        Command::Dev { mock, args } => dev(&root, mock, &args),
    }
}

fn dev(root: &Path, mock: bool, args: &[String]) -> Result<(), String> {
    if !mock {
        let home = home_dir()?;
        let status = engine::collect_status(root, &home)?;
        if !(status.cache_present && status.cache_complete && status.cache_matches_pin) {
            println!(
                "engine SDK missing or stale; fetching {} ({})",
                status.pin.version, status.key
            );
            engine::fetch_sdk(root, &status.key, &status.cache_dir)?;
        }
    }

    // `rune dev` gives watch-and-restart (or dx hot patching when installed) for the
    // interactive app. Headless snapshots pass extra args and exit immediately, so
    // use a plain cargo run for those.
    if args.is_empty() {
        let manifest = root.join("crates/solene/Cargo.toml");
        let mut rune = ProcessCommand::new("rune");
        rune.current_dir(root)
            .arg("dev")
            .arg("--manifest-path")
            .arg(&manifest)
            .args(["--bin", "solene"]);
        if !mock {
            rune.args(["--features", "real"]);
        }
        rune.arg("--");
        if mock {
            rune.arg("--mock");
        }
        if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            let socket = PathBuf::from(runtime_dir).join("solene-dev.sock");
            rune.arg("--inspect-socket").arg(socket);
        }
        match rune.status() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => {
                let label = if mock { "mock UI" } else { "Solene" };
                return Err(format!("{label} exited with {}", check_status(status)));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // Fall through to cargo run when the Rune CLI is not installed.
            }
            Err(error) => return Err(format!("failed to run rune dev: {error}")),
        }
    }

    let mut command = ProcessCommand::new("cargo");
    command.current_dir(root).args(["run", "-p", "solene"]);
    if !mock {
        command.args(["--features", "real"]);
    }
    command.arg("--");
    if mock {
        command.arg("--mock");
    }
    command.args(args);
    let status = command
        .status()
        .map_err(|error| format!("failed to run cargo: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        let label = if mock { "mock UI" } else { "Solene" };
        Err(format!("{label} exited with {}", check_status(status)))
    }
}

fn check_status(status: std::process::ExitStatus) -> String {
    status.code().map_or_else(
        || "a signal".to_string(),
        |code| format!("exit status {code}"),
    )
}

fn engine_build(root: &Path) -> Result<(), String> {
    let env_work = std::env::var_os("SOLENE_ENGINE_WORK");
    let work_dir = engine::engine_work_dir(root, env_work.as_deref());
    let free_bytes = engine::free_disk_bytes(&work_dir);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    let _decision = engine::run_engine_build_prompt(
        root,
        &work_dir,
        free_bytes,
        &mut input,
        &mut output,
        engine::run_build_script,
    )?;
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = match parse_args(&args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("error: {error}\n\n{USAGE}");
            std::process::exit(2);
        }
    };
    if let Err(error) = execute(command) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn parses_supported_cli_commands() {
        assert_eq!(
            parse_args(&args(&["engine", "status"])),
            Ok(Command::EngineStatus)
        );
        assert_eq!(
            parse_args(&args(&["engine", "fetch"])),
            Ok(Command::EngineFetch)
        );
        assert_eq!(
            parse_args(&args(&["engine", "build"])),
            Ok(Command::EngineBuild)
        );
        assert_eq!(parse_args(&args(&["check"])), Ok(Command::Check));
        assert_eq!(
            parse_args(&args(&["dev", "--mock"])),
            Ok(Command::Dev {
                mock: true,
                args: vec![]
            })
        );
        assert_eq!(
            parse_args(&args(&["dev"])),
            Ok(Command::Dev {
                mock: false,
                args: vec![]
            })
        );
        assert_eq!(
            parse_args(&args(&["dev", "--mock", "--snap", "out.png"])),
            Ok(Command::Dev {
                mock: true,
                args: vec!["--snap".to_string(), "out.png".to_string()],
            })
        );
        assert_eq!(parse_args(&args(&["--help"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["-h"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["help"])), Ok(Command::Help));
        assert_eq!(parse_args(&args(&["dev", "--help"])), Ok(Command::Help));
    }

    #[test]
    fn rejects_invalid_cli_commands() {
        assert!(parse_args(&args(&[])).is_err());
        assert!(parse_args(&args(&["engine"])).is_err());
        assert!(parse_args(&args(&["engine", "unknown"])).is_err());
        assert!(parse_args(&args(&["engine", "status", "extra"])).is_err());
        assert!(parse_args(&args(&["unknown"])).is_err());
    }
}
