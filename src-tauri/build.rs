fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "marks_layout",
        "update_panel",
        "capture_smart",
        "smart_action",
        "cancel_smart_action",
        "capture_translation",
        "translate_region",
        "translation_layout",
        "translation_ready",
        "close_translation",
        "assistant_ready",
        "assistant_status",
        "retry_shortcut",
        "set_capture_shortcut",
        "set_pin",
        "privacy_status",
        "set_privacy_mode",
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
        "save_history_preferences",
        "list_history",
        "history_detail",
        "history_image",
        "rename_history",
        "delete_history",
        "clear_history",
        "remove_history_screenshots",
        "restore_history",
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
