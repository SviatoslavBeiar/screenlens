import { invoke } from "@tauri-apps/api/core"
import { useEffect, useRef, useState } from "react"
import { Button } from "@/components/ui/button"
import { fieldClass } from "@/analysis-panel"
import { cancelAnalysis, geminiError, readGeminiSettings, type Ticket } from "@/gemini-ipc"

export function TranslationReview({ smart, sessionId, language, disabled, running, setRunning }: {
  smart?: boolean; sessionId: number; language: string; disabled: boolean; running: boolean; setRunning: (value: boolean) => void
}) {
  const [target, setTarget] = useState(language)
  const [error, setError] = useState("")
  const operation = useRef<{ ticket?: Ticket }>(undefined)
  useEffect(() => () => {
    const ticket = operation.current?.ticket
    operation.current = undefined
    if (ticket) void cancelAnalysis(ticket).catch(() => {})
  }, [])

  async function translate() {
    if (operation.current) return
    const current: { ticket?: Ticket } = {}
    operation.current = current
    setRunning(true)
    setError("")
    try {
      const { sessionId: session, nextRequestId } = await readGeminiSettings()
      if (operation.current !== current) return
      current.ticket = { sessionId: session, requestId: nextRequestId }
      await invoke("translate_region", { ...(smart ? {smart:true} : {}), ...current.ticket, captureSessionId: sessionId, language: target.trim(), approved: true })
    } catch (cause) {
      if (operation.current === current) {
        setError(cause === "invalid_language" ? "Choose a supported language tag, such as uk for Ukrainian." : geminiError(cause))
      }
    } finally {
      if (operation.current === current) {
        operation.current = undefined
        setRunning(false)
      }
    }
  }

  async function cancel() {
    const ticket = operation.current?.ticket
    if (!ticket) {
      operation.current = undefined
      setRunning(false)
      return
    }
    try { await cancelAnalysis(ticket) }
    catch (cause) { if (operation.current?.ticket === ticket) setError(geminiError(cause)) }
  }

  return <section className="grid gap-3 overflow-y-auto text-sm" aria-label={smart ? "Smart AI Overlay" : "Translate Overlay"}>
    {smart ? <p>Send this image and available local OCR text to Google Gemini for static annotations. This analysis skips history. Check suggestions before using them. Press Esc to dismiss the overlay.</p> : <>
    <label className="grid gap-1">Target language
      <input className={fieldClass} value={target} placeholder="uk for Ukrainian" maxLength={35}
        disabled={running} onChange={event => setTarget(event.target.value)} />
    </label>
    <p className="text-xs text-muted-foreground">ScreenLens reads text locally using installed OCR languages. Only recognized paragraphs and their IDs go to Gemini. This static overlay stays in place until dismissed. Press Esc to close.</p></>}
    {running ? <>
      <p role="status">{smart ? "Analyzing region…" : "Reading text and translating…"}</p>
      <Button onClick={() => void cancel()}>{smart ? "Cancel analysis" : "Cancel translation"}</Button>
    </> : <Button disabled={disabled || (!smart && !target.trim())} onClick={() => void translate()}>{smart ? "Analyze image with Gemini" : "Translate text with Gemini"}</Button>}
    {error && <p role="alert">{error}</p>}
  </section>
}
