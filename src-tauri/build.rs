fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "assistant_status",
        "retry_shortcut",
        "assistant_state",
        "read_crop_preview",
        "discard_capture",
        "selection_context",
        "submit_selection",
        "cancel_selection",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("build ScreenLens Tauri permissions");
}
