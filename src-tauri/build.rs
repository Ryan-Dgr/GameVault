fn main() {
    println!("cargo:rerun-if-changed=updater.pub");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("updater.pub");
    let key = std::fs::read_to_string(path)
        .ok()
        .filter(|key| !key.trim().is_empty());
    assert!(
        key.is_some(),
        "GameVault requires src-tauri/updater.pub. Copy the production Tauri public key there. See docs/UPDATER.md."
    );
    tauri_build::build()
}
