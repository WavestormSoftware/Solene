//! Adds the bridge build directory to the app's runtime search path when the
//! `real` engine feature is enabled.

use std::env;
use std::path::PathBuf;

/// Which commit this is, for the About page. Without git it stays unknown.
fn tell_commit() {
    let git = |arguments: &[&str]| {
        let output = std::process::Command::new("git").args(arguments).output();
        let output = output.ok().filter(|output| output.status.success())?;
        Some(String::from_utf8(output.stdout).ok()?.trim().to_string())
    };
    if let Some(log) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        println!("cargo:rerun-if-changed={log}");
    }
    if let Some(commit) = git(&["rev-parse", "--short=10", "HEAD"]) {
        println!("cargo:rustc-env=SOLENE_COMMIT={commit}");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for variable in [
        "CARGO_FEATURE_REAL",
        "SOLENE_BRIDGE_LIB_DIR",
        "SOLENE_BRIDGE_BUILD_DIR",
        "CARGO_TARGET_DIR",
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    tell_commit();
    if env::var_os("CARGO_FEATURE_REAL").is_none() {
        return;
    }

    let lib_dir = if let Some(dir) = env::var_os("SOLENE_BRIDGE_LIB_DIR") {
        PathBuf::from(dir)
    } else if let Some(dir) = env::var_os("SOLENE_BRIDGE_BUILD_DIR") {
        PathBuf::from(dir)
    } else {
        let manifest_dir =
            PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
        let workspace_root = manifest_dir
            .parent()
            .and_then(|path| path.parent())
            .expect("solene lives under crates/");
        env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| workspace_root.join("target"))
            .join("solene-bridge")
    };
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
}
