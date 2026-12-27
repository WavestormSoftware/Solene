use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        let pid = std::process::id();
        loop {
            let count = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = base.join(format!("solene-xtask-test-{pid}-{count}"));
            match fs::create_dir(&path) {
                Ok(()) => return Self { path },
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    panic!(
                        "failed to create temporary directory {}: {error}",
                        path.display()
                    )
                }
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn join(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.path.join(relative)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn write_file(path: &Path, contents: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .unwrap_or_else(|error| panic!("failed to create {}: {error}", parent.display()));
    }
    fs::write(path, contents)
        .unwrap_or_else(|error| panic!("failed to write {}: {error}", path.display()));
}

pub fn write_str(path: &Path, contents: &str) {
    write_file(path, contents.as_bytes());
}

pub fn create_sdk_layout(dir: &Path, version: &str, commit: &str, key: &str) {
    write_file(&dir.join("bin/.keep"), b"");
    write_file(&dir.join("lib/.keep"), b"");
    write_file(&dir.join("libexec/ladybird-render"), b"");
    write_file(&dir.join("include/LibWebView/.keep"), b"");
    write_file(&dir.join("share/Lagom/themes/Default.ini"), b"");
    write_file(&dir.join("engine-flags.cmake"), b"");
    write_str(
        &dir.join("manifest.toml"),
        &format!("version = \"{version}\"\ncommit = \"{commit}\"\nkey = \"{key}\"\n"),
    );
}

pub fn create_engine_root(root: &Path, version: &str, commit: &str) {
    write_str(
        &root.join("engine/pin.toml"),
        &format!(
            "[engine]\nname = \"ladybird\"\nversion = \"{version}\"\ncommit = \"{commit}\"\n\n[build]\ncmake_build_type = \"Release\"\n"
        ),
    );
    write_file(&root.join("engine/build-sdk.sh"), b"#!/usr/bin/env bash\n");
    write_file(
        &root.join("engine/fix-sdk-headers.sh"),
        b"#!/usr/bin/env bash\n",
    );
    fs::create_dir_all(root.join("engine/patches"))
        .unwrap_or_else(|error| panic!("failed to create patches dir: {error}"));
}
