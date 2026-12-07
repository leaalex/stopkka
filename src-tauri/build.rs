fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "list_apps",
            "add_app",
            "update_app",
            "remove_app",
            "open_app",
            "sign_out_app",
            "app_icons",
        ]),
    ))
    .expect("failed to run tauri-build");
}
