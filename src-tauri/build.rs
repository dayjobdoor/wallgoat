fn main() {
    // Declaring the commands puts them behind the ACL, so only the settings window may call them.
    let manifest = tauri_build::AppManifest::new().commands(&[
        "get_state",
        "save_config",
        "open_login_settings",
        "take_suggested",
        "export_settings",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("tauri-build failed");
}
