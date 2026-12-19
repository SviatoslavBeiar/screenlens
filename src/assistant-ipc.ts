import { invoke } from "@tauri-apps/api/core"
import type { Mode } from "@/gemini-ipc"

export type ShortcutStatus = {
  shortcut: string
  registered: boolean
  error?: string | null
}

export function readShortcutStatus() {
  return invoke<ShortcutStatus>("assistant_status")
}

export function retryShortcut() {
  return invoke<ShortcutStatus>("retry_shortcut")
}
export const setCaptureShortcut = (shortcut: string) => invoke<ShortcutStatus>("set_capture_shortcut", { shortcut })
export const setPin = (pinned: boolean) => invoke<void>("set_pin", { pinned })
export const saveAnalysisChoices = (mode: Mode, language?: string) => invoke<void>("save_analysis_choices", { mode, language })
export const dismissAssistant = () => invoke<void>("dismiss_assistant")
