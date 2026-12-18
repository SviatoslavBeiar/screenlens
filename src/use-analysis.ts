import { useEffect, useRef, useState } from "react"
import { cancelAnalysis, geminiError, readGeminiSettings, startAnalysis, type AnalysisImage, type Mode, type Ticket } from "@/gemini-ipc"

export type ResultState = {
  phase: "idle" | "sending" | "streaming" | "done" | "cancelled" | "failed"
  text: string
  error?: string
}

export function useAnalysis(image: AnalysisImage) {
  const [result, setResult] = useState<ResultState>({ phase: "idle", text: "" })
  const [cancelling, setCancelling] = useState(false)
  const [cancelError, setCancelError] = useState("")
  const active = useRef<{ ticket?: Ticket }>(undefined)

  useEffect(() => () => {
    const ticket = active.current?.ticket
    active.current = undefined
    if (ticket) void cancelAnalysis(ticket).catch(() => {})
  }, [])

  async function send(mode: Mode, targetLanguage: string) {
    if (active.current) return
    const operation: { ticket?: Ticket } = {}
    active.current = operation
    setResult({ phase: "sending", text: "" })
    setCancelling(false)
    setCancelError("")
    try {
      const { sessionId, nextRequestId } = await readGeminiSettings()
      if (active.current !== operation) return
      const ticket = { sessionId, requestId: nextRequestId }
      operation.ticket = ticket
      await startAnalysis(ticket, image, mode, mode === "translate" ? targetLanguage : undefined, (event) => {
        if (active.current !== operation || event.sessionId !== ticket.sessionId || event.requestId !== ticket.requestId) return
        if (event.kind === "delta") {
          setResult((previous) => ({ phase: "streaming", text: previous.text + event.text }))
          return
        }
        active.current = undefined
        setCancelling(false)
        setCancelError("")
        setResult((previous) => event.kind === "error"
          ? { ...previous, phase: "failed", error: geminiError(event.code) }
          : { ...previous, phase: event.kind })
      })
    } catch (cause) {
      if (active.current !== operation) return
      active.current = undefined
      setCancelling(false)
      setCancelError("")
      setResult((previous) => ({ ...previous, phase: "failed", error: geminiError(cause) }))
    }
  }

  async function cancel() {
    const operation = active.current
    if (!operation || cancelling) return
    if (!operation.ticket) {
      active.current = undefined
      setResult({ phase: "cancelled", text: "" })
      return
    }
    setCancelling(true)
    setCancelError("")
    try {
      await cancelAnalysis(operation.ticket)
    } catch (cause) {
      if (active.current !== operation) return
      setCancelling(false)
      setCancelError(geminiError(cause))
    }
  }

  return {
    result, cancelling, cancelError, send, cancel,
    running: result.phase === "sending" || result.phase === "streaming",
  }
}
