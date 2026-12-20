import { invoke } from "@tauri-apps/api/core"
import type { Mode } from "@/gemini-ipc"

export type CaptureIntent = "capture" | "translation" | "smart"
export type ShortcutStatus = {
  shortcut: string
  registered: boolean
  error?: string | null
}

export function readShortcutStatus(intent: CaptureIntent = "capture") {
  return invoke<ShortcutStatus>("assistant_status", { intent })
}

export function retryShortcut() {
  return invoke<ShortcutStatus>("retry_shortcut")
}
export const setCaptureShortcut = (shortcut: string, intent: CaptureIntent = "capture") => invoke<ShortcutStatus>("set_capture_shortcut", { shortcut, intent })
export const setPin = (pinned: boolean) => invoke<void>("set_pin", { pinned })
export type PrivacyStatus = {
  state: "off" | "excluded" | "monitor_only" | "unknown" | "unsupported"
  requested: boolean
  error?: "unsupported" | "unconfirmed" | "native_failed" | "save_failed" | null
}
export const readPrivacyStatus = () => invoke<PrivacyStatus>("privacy_status")
export const setPrivacyMode = (enabled: boolean) => invoke<PrivacyStatus>("set_privacy_mode", { enabled })
export const saveAnalysisChoices = (mode: Mode, language?: string) => invoke<void>("save_analysis_choices", { mode, language })
export const dismissAssistant = () => invoke<void>("dismiss_assistant")
export const signalAssistantReady = () => invoke<void>("assistant_ready")
