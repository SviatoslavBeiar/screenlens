fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "assistant_status",
        "retry_shortcut",
        "set_capture_shortcut",
        "set_pin",
        "save_analysis_choices",
        "dismiss_assistant",
        "assistant_state",
        "read_crop_preview",
        "discard_capture",
        "capture_again",
        "selection_context",
        "submit_selection",
        "cancel_selection",
        "gemini_settings",
        "save_gemini_preferences",
        "enter_gemini_key",
        "remove_gemini_key",
        "test_gemini_connection",
        "start_analysis",
        "cancel_analysis",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("build ScreenLens Tauri permissions");
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=resources/gemini_key.rc");
        embed_resource::compile("resources/gemini_key.rc", embed_resource::NONE)
            .manifest_required()
            .expect("compile native Gemini key dialog");
    }
}
