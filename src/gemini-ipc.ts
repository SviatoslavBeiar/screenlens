import { Channel, invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import type { HistoryPreferences } from "@/history-ipc"

export type Mode = "explain" | "translate" | "fix_code" | "ask"
export type DesktopPreferences = { shortcut: string; pinned: boolean; privacyMode: boolean; lastMode: Mode; windowSize: { width: number; height: number } }
export type GeminiPreferences = { modelId: string; targetLanguage: string; desktop?: DesktopPreferences; history?: HistoryPreferences }
export type AnalysisOptions = { question?: string; followUp?: boolean }
export type GeminiView = {
  preferences: GeminiPreferences
  settingsError: string | null
  credentialStatus: "missing" | "configured" | "unavailable"
  sessionId: number
  nextRequestId: number
}
export type Ticket = { sessionId: number; requestId: number }
export type AnalysisImage = { kind: "synthetic" } | { kind: "capture"; captureSessionId: number }
export type AnalysisEvent = Ticket & (
  | { kind: "delta"; text: string }
  | { kind: "done" | "cancelled" }
  | { kind: "error"; code: string }
  | { kind: "history_error"; code: string }
)

export const readGeminiSettings = () => invoke<GeminiView>("gemini_settings")
export const saveGeminiPreferences = (preferences: GeminiPreferences) => invoke<void>("save_gemini_preferences", { preferences })
export const enterGeminiKey = () => invoke<void>("enter_gemini_key")
export const removeGeminiKey = () => invoke<void>("remove_gemini_key")
export const testGeminiConnection = () => invoke<void>("test_gemini_connection")
export const cancelAnalysis = (ticket: Ticket) => invoke<void>("cancel_analysis", ticket)
export const onOpenGeminiSettings = (open: () => void) => listen("open-gemini-settings", open)
export const onDismissGeminiSettings = (close: () => void) => listen("gemini-settings-dismissed", close)

export function startAnalysis(
  ticket: Ticket,
  image: AnalysisImage,
  mode: Mode,
  targetLanguage: string | undefined,
  receive: (event: AnalysisEvent) => void,
  options?: AnalysisOptions,
) {
  const channel = new Channel<AnalysisEvent>()
  channel.onmessage = receive
  return invoke<void>("start_analysis", { request: { ...ticket, image, mode, targetLanguage, ...options, approved: true }, channel })
}

export function geminiError(error: unknown) {
  switch (error) {
    case "ocr_limit": return "Too much text for one overlay. Select a smaller region."
    case "ocr_timeout": return "Local text recognition timed out. Select a smaller region."
    case "ocr_unavailable": return "Local OCR failed. Install Tesseract with English, German, Polish or Ukrainian data in Program Files and try again."
    case "no_text": return "No text detected. Select a clearer or larger text region."
    case "invalid_annotations": return "Invalid annotations. Retry or select a clearer region."
    case "cancelled": return "Request cancelled."
    case "invalid_translation": return "Gemini returned incomplete or invalid translations. Retry or select fewer lines."
    case "overlay_unavailable": return "Could not display the overlay. Capture the region again."
    case "missing_key": return "Add a Gemini API key in the native dialog."
    case "invalid_key": return "Enter a valid Gemini API key without spaces or line breaks."
    case "rejected_key": return "Gemini rejected the key or project access. Check the key and its permissions."
    case "vault_unavailable": return "Windows Credential Manager is unavailable. Unlock your Windows session and try again."
    case "native_dialog_unavailable": return "Windows could not open the key-entry dialog. Reopen Settings and try again."
    case "settings_unavailable": return "Gemini preferences could not be read or saved. Check access to the ScreenLens settings folder."
    case "invalid_model": return "Choose an available Gemini model ID with image input and text output."
    case "invalid_language": return "Enter a language tag such as en, pl, or pt-BR."
    case "invalid_question": return "Enter a question of 1–2,000 UTF-8 bytes."
    case "conversation_limit": return "This conversation reached its context limit. Start a new analysis on the same crop."
    case "no_conversation": return "Complete an analysis before sending a follow-up."
    case "rate_limited": return "Gemini reported a quota or rate limit. Check your project limits before retrying."
    case "network": return "Could not reach Gemini. Check your internet connection and try again."
    case "timeout": return "Gemini did not respond in time. Try again when ready."
    case "blocked": return "Gemini blocked the request or response."
    case "empty": return "Gemini finished without returning text. Check the selected model and try again."
    case "malformed_stream": return "Gemini returned an unreadable stream. Any visible answer is incomplete."
    case "interrupted_stream": return "The Gemini stream ended early. Any visible answer is incomplete."
    case "output_limit": return "The response reached its output limit. The visible answer is incomplete."
    case "busy": return "Finish or cancel the current Gemini operation first."
    case "stale_request": return "This Gemini request expired. Try sending again."
    case "stale_capture": return "This capture has ended. Select a region again."
    case "image_too_large": return "The reviewed image exceeds the 8 MiB Gemini upload limit. Capture a smaller region."
    case "invalid_image": return "The selected image could not be sent. Capture a new region or reopen Settings for the sample."
    case "consent_required": return "Use Send to Gemini to approve sharing this image."
    default: return "Gemini rejected the operation. Check your project access and model capabilities."
  }
}
