use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../../..");
    let script = root.join("apps/desktop/scripts/fetch-video-engine.mjs");
    let lock = root.join("crates/vault-video-player/engine.lock.json");
    println!("cargo:rerun-if-changed={}", script.display());
    println!("cargo:rerun-if-changed={}", lock.display());
    println!(
        "cargo:rerun-if-changed={}",
        root.join("crates/vault-video-player/licenses").display()
    );
    let cache = manifest.join("resources/engine");
    let status = Command::new("node")
        .arg(script)
        .arg("--cache-dir")
        .arg(&cache)
        .status()
        .expect("node is required to fetch the pinned video engine");
    if !status.success() {
        panic!("pinned video engine fetch/verification failed");
    }
    tauri_build::build()
}
