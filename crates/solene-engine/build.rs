//! Builds and links the C++ bridge when the `real` feature is enabled.
//!
//! With `SOLENE_BRIDGE_LIB_DIR` set, links the `libsolene_bridge.so` in that
//! directory without running CMake. Otherwise CMake configures and builds
//! `bridge/` into `target/solene-bridge` using the fetched engine SDK (from
//! `SOLENE_ENGINE_SDK`, or the cached SDK for the current engine key).

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("solene-engine lives under crates/")
        .to_path_buf();
    tell_facts(&workspace_root);
    if env::var_os("CARGO_FEATURE_REAL").is_none() {
        return;
    }
    let bridge_source = workspace_root.join("bridge");

    for path in [
        "CMakeLists.txt",
        "include/solene_bridge.h",
        "src/bridge_internal.h",
        "src",
    ] {
        println!(
            "cargo:rerun-if-changed={}",
            bridge_source.join(path).display()
        );
    }
    for variable in [
        "SOLENE_ENGINE_SDK",
        "SOLENE_BRIDGE_LIB_DIR",
        "SOLENE_BRIDGE_RPATH",
        "SOLENE_BRIDGE_BUILD_DIR",
        "SOLENE_BRIDGE_SKIP_BUILD",
        "SOLENE_BRIDGE_CXX",
        "CXX",
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
    }

    let target_os = env::var("CARGO_CFG_TARGET_OS").expect("CARGO_CFG_TARGET_OS");
    if let Some(lib_dir) = env::var_os("SOLENE_BRIDGE_LIB_DIR") {
        let lib_dir = PathBuf::from(lib_dir);
        emit_link(&lib_dir, &target_os);
        return;
    }
    if target_os != "linux" {
        panic!("set SOLENE_BRIDGE_LIB_DIR for {target_os}; dist/build-windows.sh does that");
    }

    let build_dir = env::var_os("SOLENE_BRIDGE_BUILD_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let target_dir = env::var_os("CARGO_TARGET_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| workspace_root.join("target"));
            target_dir.join("solene-bridge")
        });
    let library_path = build_dir.join("libsolene_bridge.so");
    let skip_build = env::var_os("SOLENE_BRIDGE_SKIP_BUILD").is_some_and(|value| value != "0");

    if !(skip_build && library_path.exists()) {
        let sdk = find_sdk(&workspace_root);
        let fresh_configure = !build_dir.join("CMakeCache.txt").exists();
        let mut configure = Command::new("cmake");
        configure
            .arg("-S")
            .arg(&bridge_source)
            .arg("-B")
            .arg(&build_dir);
        if fresh_configure {
            configure.arg("-G").arg("Ninja");
        }
        configure
            .arg("-DCMAKE_BUILD_TYPE=Release")
            // An older build kept these.
            .args(["-USOLENE_BRIDGE_RPATH", "-USOLENE_BRIDGE_DEFAULT_SDK_DIR"])
            .arg(format!("-DSOLENE_ENGINE_SDK={}", sdk.display()));
        if fresh_configure && let Some(cxx) = selected_cxx() {
            configure.arg(format!("-DCMAKE_CXX_COMPILER={cxx}"));
        }
        run(configure, "configure the bridge");

        let mut build = Command::new("cmake");
        build
            .arg("--build")
            .arg(&build_dir)
            .arg("--target")
            .arg("solene_bridge")
            .arg("--parallel");
        if let Some(jobs) = env::var_os("NUM_JOBS") {
            build.arg(jobs);
        }
        run(build, "build the bridge");
    }

    if !library_path.exists() {
        panic!(
            "solene_bridge library was not produced at {}; build bridge/ with CMake or set SOLENE_BRIDGE_LIB_DIR",
            library_path.display()
        );
    }
    emit_link(&build_dir, &target_os);
}

/// What `solene_engine::build` says about the engine.
fn tell_facts(workspace_root: &Path) {
    let engine = workspace_root.join("engine");
    let (pin, patches) = (engine.join("pin.toml"), engine.join("patches"));
    println!("cargo:rerun-if-changed={}", pin.display());
    println!("cargo:rerun-if-changed={}", patches.display());
    let text = std::fs::read_to_string(&pin).expect("engine/pin.toml");
    let value = |name: &str| {
        let mut lines = text.lines().filter_map(|line| line.split_once('='));
        let (_, value) = lines
            .find(|(key, _)| key.trim() == name)
            .unwrap_or_else(|| panic!("engine/pin.toml has no {name}"));
        value.trim().trim_matches('"').to_string()
    };
    // 0001-print-to-pdf.patch
    let mut names: Vec<String> = std::fs::read_dir(&patches)
        .expect("engine/patches")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| {
            let name = name.strip_suffix(".patch")?;
            Some(name.to_string())
        })
        .collect();
    names.sort();
    println!("cargo:rustc-env=SOLENE_ENGINE_VERSION={}", value("version"));
    println!("cargo:rustc-env=SOLENE_ENGINE_COMMIT={}", value("commit"));
    println!("cargo:rustc-env=SOLENE_ENGINE_PATCHES={}", names.join(","));
}

fn emit_link(lib_dir: &Path, target_os: &str) {
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=dylib=solene_bridge");
    if target_os == "linux" {
        // An installed Solene finds the bridge relative to itself.
        let rpath = env::var("SOLENE_BRIDGE_RPATH").unwrap_or(lib_dir.display().to_string());
        println!("cargo:rustc-link-arg=-Wl,-rpath,{rpath}");
    }
}

fn selected_cxx() -> Option<String> {
    if let Some(cxx) = env::var_os("SOLENE_BRIDGE_CXX").or_else(|| env::var_os("CXX")) {
        return Some(cxx.to_string_lossy().into_owned());
    }
    let has_clang = Command::new("clang++")
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    has_clang.then(|| "clang++".to_string())
}

fn find_sdk(workspace_root: &Path) -> PathBuf {
    if let Some(sdk) = env::var_os("SOLENE_ENGINE_SDK").filter(|value| !value.is_empty()) {
        let path = PathBuf::from(sdk);
        require_sdk(&path);
        return path;
    }

    let key_output = Command::new("bash")
        .arg(workspace_root.join("engine").join("build-sdk.sh"))
        .arg("key")
        .current_dir(workspace_root)
        .output();
    let key = match key_output {
        Ok(output) if output.status.success() => {
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        }
        _ => panic!(
            "could not read SOLENE_ENGINE_SDK and failed to run engine/build-sdk.sh key; \
             set SOLENE_ENGINE_SDK to the fetched SDK directory"
        ),
    };
    let home = env::var_os("HOME").expect("HOME is not set");
    let sdk = PathBuf::from(home)
        .join(".cache")
        .join("solene")
        .join("engine")
        .join(key);
    if !sdk.exists() {
        panic!(
            "engine SDK {} is not fetched; run `cargo xtask engine fetch` or set SOLENE_ENGINE_SDK",
            sdk.display()
        );
    }
    require_sdk(&sdk);
    sdk
}

fn require_sdk(sdk: &Path) {
    if !sdk.join("engine-flags.cmake").exists()
        || !sdk.join("share/Lagom/LagomConfig.cmake").exists()
    {
        panic!(
            "{} is not a Solene engine SDK directory (missing engine-flags.cmake or share/Lagom/LagomConfig.cmake)",
            sdk.display()
        );
    }
}

fn run(mut command: Command, what: &str) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("failed to run {what}: {error}"));
    if !status.success() {
        panic!("failed to {what}: {status}");
    }
}
