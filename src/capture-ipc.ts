import type { CaptureIntent } from "@/assistant-ipc"
import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"

export type Point = { x: number; y: number }
export type DragEndpoints = { start: Point; end: Point }
export type PreviewMeta = { sessionId: number; width: number; height: number }
export type SelectionContext = PreviewMeta & { scale: number }
export type AssistantCapture = { intent?: CaptureIntent; preview: PreviewMeta | null; error: string | null; restored?: { question: string; answer: string }[] | null }

export const readCapture = () => invoke<AssistantCapture>("assistant_state")
export const readSelection = () => invoke<SelectionContext | null>("selection_context")
export const readPreview = (sessionId: number) => invoke<ArrayBuffer>("read_crop_preview", { sessionId })
export const discardCapture = (sessionId: number) => invoke<void>("discard_capture", { sessionId })
export const captureSmart = () => invoke<void>("capture_smart")
export const captureTranslation = () => invoke<void>("capture_translation")
export const captureAgain = () => invoke<void>("capture_again")
export const cancelSelection = (sessionId: number) => invoke<void>("cancel_selection", { sessionId })
export const submitSelection = (sessionId: number, dragEndpoints: DragEndpoints) =>
  invoke<void>("submit_selection", { sessionId, dragEndpoints })
export const onCaptureChanged = (refresh: () => void) => listen("capture-session-changed", refresh)

export function captureErrorMessage(error: unknown) {
  switch (error) {
    case "display_changed": return "The display changed during selection. Start another capture."
    case "selection_too_small": return "Drag a region at least 4 × 4 pixels."
    case "invalid_selection": return "This region is invalid. Drag another selection."
    case "too_large": return "This display or image exceeds the capture size limit. Try a smaller region or another display."
    case "stale_session": return "This capture has ended. Start another capture."
    case "preview_failed": return "The capture preview could not be prepared. Try another capture."
    case "busy": return "Finish or cancel the current operation before starting another capture."
    default: return "Screen capture is unavailable on this desktop. Try another application or display."
  }
}
