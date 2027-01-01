//! Adds the folder of the bridge to the app's runtime search path when the
//! `real` engine feature is enabled, and the icon and version on Windows.

use std::env;
use std::path::PathBuf;

/// Which commit this is, for the About page. Without git it stays unknown.
fn tell_commit() {
    println!("cargo:rerun-if-env-changed=SOLENE_COMMIT");
    if env::var_os("SOLENE_COMMIT").is_some() {
        return;
    }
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

/// What Explorer and the taskbar show. Needs `llvm-rc`; without it the program
/// works all the same.
fn add_resources() {
    let variable = |name| PathBuf::from(env::var_os(name).expect("set by Cargo"));
    let (root, out) = (variable("CARGO_MANIFEST_DIR"), variable("OUT_DIR"));
    let icon = root.join("../../solene-logos/solene.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let icon = icon.display().to_string().replace('\\', "\\\\");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let text = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Wavestorm Software"
      VALUE "FileDescription", "Solene"
      VALUE "FileVersion", "{version}"
      VALUE "OriginalFilename", "solene.exe"
      VALUE "ProductName", "Solene"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let (source, resources) = (out.join("solene.rc"), out.join("solene.res"));
    std::fs::write(&source, text).expect("write solene.rc");
    let made = std::process::Command::new("llvm-rc")
        .arg("/fo")
        .arg(&resources)
        .arg(&source)
        .status()
        .is_ok_and(|status| status.success());
    if made {
        println!("cargo:rustc-link-arg-bins={}", resources.display());
    } else {
        println!("cargo:warning=llvm-rc is missing, so solene.exe gets no icon");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for variable in [
        "CARGO_FEATURE_REAL",
        "SOLENE_BRIDGE_LIB_DIR",
        "SOLENE_BRIDGE_RPATH",
        "SOLENE_BRIDGE_BUILD_DIR",
        "CARGO_TARGET_DIR",
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
    }
    tell_commit();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        add_resources();
        return;
    }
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
    // An installed Solene finds the bridge relative to itself.
    let rpath = env::var("SOLENE_BRIDGE_RPATH").unwrap_or(lib_dir.display().to_string());
    println!("cargo:rustc-link-arg=-Wl,-rpath,{rpath}");
}
