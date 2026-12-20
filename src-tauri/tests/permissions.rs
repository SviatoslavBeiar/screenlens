use serde_json::{json, Value};

#[test]
fn assistant_and_overlay_have_separate_local_permissions() {
    let assistant: Value =
        serde_json::from_str(include_str!("../capabilities/assistant.json")).unwrap();
    let overlay: Value =
        serde_json::from_str(include_str!("../capabilities/overlay.json")).unwrap();
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();

    assert_eq!(assistant["windows"], json!(["assistant"]));
    assert_eq!(
        assistant["permissions"],
        json!([
            "allow-capture-smart",
            "allow-capture-translation",
            "allow-translate-region",
            "allow-assistant-ready",
            "allow-assistant-status",
            "allow-retry-shortcut",
            "allow-set-capture-shortcut",
            "allow-set-pin",
            "allow-privacy-status",
            "allow-set-privacy-mode",
            "allow-save-analysis-choices",
            "allow-dismiss-assistant",
            "allow-assistant-state",
            "allow-read-crop-preview",
            "allow-discard-capture",
            "allow-capture-again",
            "allow-gemini-settings",
            "allow-save-gemini-preferences",
            "allow-enter-gemini-key",
            "allow-remove-gemini-key",
            "allow-test-gemini-connection",
            "allow-start-analysis",
            "allow-cancel-analysis",
            "allow-save-history-preferences",
            "allow-list-history",
            "allow-history-detail",
            "allow-history-image",
            "allow-rename-history",
            "allow-delete-history",
            "allow-clear-history",
            "allow-remove-history-screenshots",
            "allow-restore-history",
            "clipboard-manager:allow-write-text",
            "core:event:allow-listen",
            "core:event:allow-unlisten"
        ])
    );
    assert!(assistant.get("remote").is_none());
    assert_eq!(overlay["windows"], json!(["overlay"]));
    assert_eq!(
        overlay["permissions"],
        json!([
            "allow-selection-context",
            "allow-submit-selection",
            "allow-cancel-selection",
            "core:event:allow-listen",
            "core:event:allow-unlisten"
        ])
    );
    assert!(overlay.get("remote").is_none());
    assert_eq!(
        config["app"]["security"]["capabilities"],
        json!(["assistant", "overlay", "translation", "smart", "marks"])
    );
    let windows = config["app"]["windows"].as_array().unwrap();
    assert_eq!(windows.len(), 5);
    let smart: Value = serde_json::from_str(include_str!("../capabilities/smart.json")).unwrap();
    assert_eq!(smart["windows"], json!(["smart"]));
    assert_eq!(
        smart["permissions"],
        json!([
            "allow-translation-layout",
            "allow-translation-ready",
            "allow-close-translation",
            "allow-update-panel",
            "allow-smart-action",
            "allow-cancel-smart-action",
            "clipboard-manager:allow-write-text"
        ])
    );
    let marks: Value = serde_json::from_str(include_str!("../capabilities/marks.json")).unwrap();
    assert_eq!(marks["windows"], json!(["marks"]));
    assert_eq!(
        marks["permissions"],
        json!([
            "allow-marks-layout",
            "allow-translation-ready",
            "allow-close-translation",
            "core:event:allow-listen",
            "core:event:allow-unlisten"
        ])
    );
    for field in ["create", "visible", "focusable"] {
        assert_eq!(windows[4][field], false);
    }
    assert_eq!(windows[3]["create"], false);
    assert_eq!(windows[3]["visible"], false);
    assert_eq!(windows[2]["create"], false);
    assert_eq!(windows[2]["visible"], false);
    assert_eq!(windows[2]["transparent"], true);
    let translation: Value =
        serde_json::from_str(include_str!("../capabilities/translation.json")).unwrap();
    assert_eq!(translation["windows"], json!(["translation"]));
    assert!(translation.get("remote").is_none());
    assert_eq!(
        translation["permissions"],
        json!([
            "allow-translation-layout",
            "allow-translation-ready",
            "allow-close-translation"
        ])
    );
    assert_eq!(windows[0]["label"], "assistant");
    assert_eq!(windows[0]["create"], false);
    assert_eq!(windows[0]["visible"], false);
    assert_eq!(windows[0]["focus"], false);
    assert_eq!(windows[0]["theme"], "Dark");
    assert_eq!(windows[0]["backgroundColor"], json!([20, 23, 32, 255]));
    assert_eq!(windows[1]["label"], "overlay");
    assert_eq!(windows[1]["visible"], false);
    assert_eq!(windows[1]["backgroundColor"], json!([0, 0, 0, 0]));
}
