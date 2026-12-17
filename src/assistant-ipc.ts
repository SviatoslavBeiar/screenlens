import { invoke } from "@tauri-apps/api/core"

export type ShortcutStatus = {
  shortcut: string
  registered: boolean
}

export function readShortcutStatus() {
  return invoke<ShortcutStatus>("assistant_status")
}

export function retryShortcut() {
  return invoke<ShortcutStatus>("retry_shortcut")
}
