fn main() {
    let manifest =
        tauri_build::AppManifest::new().commands(&["assistant_status", "retry_shortcut"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("build ScreenLens Tauri permissions");
}
