import { useEffect, useRef, useState } from "react"
import { cancelAnalysis, geminiError, readGeminiSettings, startAnalysis, type AnalysisImage, type AnalysisOptions, type Mode, type Ticket } from "@/gemini-ipc"
import { historyError } from "@/history-ipc"

export type ResultState = {
  phase: "idle" | "sending" | "streaming" | "done" | "cancelled" | "failed"
  text: string
  error?: string
  question?: string
  historyWarning?: string
}

export type ConversationTurn = { question: string; text: string }
const titles: Record<Mode, string> = { explain: "Explain", translate: "Translate", fix_code: "Fix Code", ask: "Ask" }

export function useAnalysis(image: AnalysisImage, restored?: { question: string; answer: string }[]) {
  const last = restored?.at(-1)
  const [result, setResult] = useState<ResultState>(last ? { phase: "done", question: last.question, text: last.answer } : { phase: "idle", text: "" })
  const [history, setHistory] = useState<ConversationTurn[]>(restored?.slice(0, -1).map(turn => ({ question: turn.question, text: turn.answer })) ?? [])
  const [cancelling, setCancelling] = useState(false)
  const [cancelError, setCancelError] = useState("")
  const active = useRef<{ ticket?: Ticket }>(undefined)

  useEffect(() => () => {
    const ticket = active.current?.ticket
    active.current = undefined
    if (ticket) void cancelAnalysis(ticket).catch(() => {})
  }, [])

  async function send(mode: Mode, targetLanguage: string, options?: AnalysisOptions) {
    if (active.current) return
    if (options?.followUp && result.phase === "done") {
      setHistory((turns) => [...turns, { question: result.question ?? "Analysis", text: result.text }])
    } else if (!options?.followUp) {
      setHistory([])
    }
    const operation: { ticket?: Ticket } = {}
    active.current = operation
    setResult({ phase: "sending", text: "", question: options?.question ?? (mode === "translate" ? `Translate to ${targetLanguage}` : titles[mode]) })
    setCancelling(false)
    setCancelError("")
    try {
      const { sessionId, nextRequestId } = await readGeminiSettings()
      if (active.current !== operation) return
      const ticket = { sessionId, requestId: nextRequestId }
      operation.ticket = ticket
      const receive: Parameters<typeof startAnalysis>[4] = (event) => {
        if (active.current !== operation || event.sessionId !== ticket.sessionId || event.requestId !== ticket.requestId) return
        if (event.kind === "delta") {
          setResult((previous) => ({ ...previous, phase: "streaming", text: previous.text + event.text }))
          return
        }
        if (event.kind === "history_error") {
          setResult((previous) => ({ ...previous, historyWarning: `Response completed, but history could not be saved. ${historyError(event.code)}` }))
          return
        }
        active.current = undefined
        setCancelling(false)
        setCancelError("")
        setResult((previous) => event.kind === "error"
          ? { ...previous, phase: "failed", error: geminiError(event.code) }
          : { ...previous, phase: event.kind })
      }
      if (options) await startAnalysis(ticket, image, mode, mode === "translate" ? targetLanguage : undefined, receive, options)
      else await startAnalysis(ticket, image, mode, mode === "translate" ? targetLanguage : undefined, receive)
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
      setResult((previous) => ({ ...previous, phase: "cancelled", text: "" }))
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
    result, history, cancelling, cancelError, send, cancel,
    running: result.phase === "sending" || result.phase === "streaming",
  }
}
