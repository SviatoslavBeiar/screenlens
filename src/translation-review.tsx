import { invoke } from "@tauri-apps/api/core"
import { useEffect, useRef, useState } from "react"
import { Button } from "@/components/ui/button"
import { fieldClass } from "@/analysis-panel"
import { cancelAnalysis, geminiError, readGeminiSettings, type Ticket } from "@/gemini-ipc"

export function TranslationReview({ sessionId, language, disabled, running, setRunning }: {
  sessionId: number; language: string; disabled: boolean; running: boolean; setRunning: (value: boolean) => void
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
      await invoke("translate_region", { ...current.ticket, captureSessionId: sessionId, language: target.trim(), approved: true })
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

  return <section className="grid gap-3 overflow-y-auto text-sm" aria-label="Translate Overlay">
    <label className="grid gap-1">Target language
      <input className={fieldClass} value={target} placeholder="uk for Ukrainian" maxLength={35}
        disabled={running} onChange={event => setTarget(event.target.value)} />
    </label>
    <p className="text-xs text-muted-foreground">ScreenLens reads text locally using installed OCR languages. Only recognized paragraphs and their IDs go to Gemini. This static overlay stays in place until dismissed. Press Esc to close.</p>
    {running ? <>
      <p role="status">Reading text and translating…</p>
      <Button onClick={() => void cancel()}>Cancel translation</Button>
    </> : <Button disabled={disabled || !target.trim()} onClick={() => void translate()}>Translate text with Gemini</Button>}
    {error && <p role="alert">{error}</p>}
  </section>
}
