import { invoke } from "@tauri-apps/api/core"
import type { Mode } from "@/gemini-ipc"

export type HistoryPreferences = { enabled: boolean; saveScreenshots: boolean; retentionDays: 7 | 30 | 90 | null }
export const defaultHistoryPreferences: HistoryPreferences = { enabled: false, saveScreenshots: false, retentionDays: 30 }

export type HistorySummary = {
  id: number; title: string; createdAt: number; updatedAt: number; mode: Mode
  width: number; height: number; hasImage: boolean
}
export type HistoryMessage = { id: number; role: "user" | "assistant"; text: string; createdAt: number; model: string | null }
export type HistoryDetail = { conversation: HistorySummary; messages: HistoryMessage[]; canRestore: boolean }

export const saveHistoryPreferences = (preferences: HistoryPreferences) => invoke<void>("save_history_preferences", { preferences })
export const listHistory = (query: string, limit: number, offset: number) => invoke<HistorySummary[]>("list_history", { query, limit, offset })
export const historyDetail = (id: number) => invoke<HistoryDetail>("history_detail", { id })
export const historyImage = (id: number) => invoke<ArrayBuffer>("history_image", { id })
export const renameHistory = (id: number, title: string) => invoke<void>("rename_history", { id, title })
export const deleteHistory = (id: number) => invoke<void>("delete_history", { id })
export const clearHistory = () => invoke<void>("clear_history")
export const removeHistoryScreenshots = () => invoke<void>("remove_history_screenshots")
export const restoreHistory = (id: number) => invoke<void>("restore_history", { id })

export function historyError(error: unknown) {
  switch (error) {
    case "migration": return "History database could not be upgraded. The existing database is preserved."
    case "invalid_input": return "Check the title or search value and try again."
    case "not_found": return "This conversation is no longer available."
    case "changed": return "History or the current capture changed. Try again."
    case "missing_image": return "No saved screenshot is available. Capture a new region for image analysis."
    case "invalid_image": return "The saved screenshot could not be read safely."
    case "conversation_limit": return "This conversation reached its context limit. Capture a new region to continue."
    case "busy": return "Finish or cancel the current analysis first."
    default: return "Local history is unavailable. Try again later."
  }
}
