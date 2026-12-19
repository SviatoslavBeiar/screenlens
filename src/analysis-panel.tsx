import { writeText } from "@tauri-apps/plugin-clipboard-manager"
import { Copy, MessageSquare, Languages, Code2, Sparkles } from "lucide-react"
import { isValidElement, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react"
import Markdown from "react-markdown"
import { Button } from "@/components/ui/button"
import { saveAnalysisChoices } from "@/assistant-ipc"
import { geminiError, type Mode } from "@/gemini-ipc"
import type { useAnalysis } from "@/use-analysis"

export const fieldClass = "min-w-0 rounded-md border border-border bg-background px-2 py-1.5 text-sm focus-visible:outline-2 focus-visible:outline-primary"
const textElements = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "ol", "ul", "li", "strong", "em", "blockquote", "pre", "code", "br", "hr"]
const modes = [
  { value: "explain", label: "Explain", Icon: Sparkles },
  { value: "translate", label: "Translate", Icon: Languages },
  { value: "fix_code", label: "Fix Code", Icon: Code2 },
  { value: "ask", label: "Ask", Icon: MessageSquare },
] as const
const responseStatus = {
  idle: "", sending: "Starting request…", streaming: "Receiving response…",
  done: "Response complete.", cancelled: "Response cancelled.", failed: "",
}

function validQuestion(value: string) {
  return value.trim().length > 0 && new TextEncoder().encode(value.trim()).length <= 2000
}

export function CopyText({ text, code = false }: { text: string; code?: boolean }) {
  const [status, setStatus] = useState("")
  return (
    <div className="flex flex-wrap items-center gap-2">
      <Button type="button" variant="outline" className="h-7 px-2 text-xs" onClick={async () => {
        try {
          await writeText(text)
          setStatus(code ? "Code copied." : "Response copied.")
        } catch { setStatus("Could not copy. Try again.") }
      }}><Copy aria-hidden="true" size={13} /> {code ? "Copy code" : "Copy response"}</Button>
      <span role="status" className="text-xs text-muted-foreground">{status}</span>
    </div>
  )
}

export function ResponseMarkdown({ text, running = false }: { text: string; running?: boolean }) {
  return (
    <div className="model-response min-w-0 text-sm">
      <Markdown skipHtml allowedElements={textElements} unwrapDisallowed components={{
        pre: ({ children }) => {
          const code = isValidElement<{ children?: ReactNode }>(children) && typeof children.props.children === "string" ? children.props.children : ""
          return <div className="grid min-w-0 gap-1"><pre tabIndex={0}>{children}</pre>{!running && code && <CopyText code text={code} />}</div>
        },
      }}>{text}</Markdown>
    </div>
  )
}

export function AnalysisPanel({
  analysis, defaultLanguage, defaultMode = "explain", disabled, synthetic = false, keyboardEnabled = true, restored = false,
}: {
  analysis: ReturnType<typeof useAnalysis>
  defaultLanguage: string
  defaultMode?: Mode
  disabled: boolean
  synthetic?: boolean
  keyboardEnabled?: boolean
  restored?: boolean
}) {
  const [selection, setSelection] = useState<Mode>()
  const [language, setLanguage] = useState<string>()
  const [question, setQuestion] = useState("")
  const [followUp, setFollowUp] = useState("")
  const [preferenceError, setPreferenceError] = useState("")
  const responsePane = useRef<HTMLDivElement>(null)
  const followScroll = useRef(true)
  const { result, history, running, cancelling, cancelError, send, cancel } = analysis
  const mode = selection ?? defaultMode
  const targetLanguage = language ?? defaultLanguage
  const incomplete = result.text && (result.phase === "cancelled" || result.phase === "failed")
  const completeTurns = history.length + (result.phase === "done" ? 1 : 0)
  const canSend = !disabled && !running && (mode !== "translate" || !!targetLanguage.trim()) && (mode !== "ask" || validQuestion(question))
  const canFollow = !disabled && !running && completeTurns > 0 && completeTurns < 6 && validQuestion(followUp)

  useLayoutEffect(() => {
    if (responsePane.current && followScroll.current) responsePane.current.scrollTop = responsePane.current.scrollHeight
  }, [result.text, history.length])

  useEffect(() => {
    if (result.phase === "done") setFollowUp("")
  }, [result.phase])

  function persist(next: Mode, nextLanguage?: string) {
    if (synthetic) return
    setPreferenceError("")
    void saveAnalysisChoices(next, nextLanguage).catch((cause) => setPreferenceError(geminiError(cause)))
  }

  function select(next: Mode) {
    if (running) return
    setSelection(next)
    persist(next)
  }

  function submit() {
    if (!canSend) return
    followScroll.current = true
    setFollowUp("")
    void send(mode, targetLanguage.trim(), mode === "ask" ? { question: question.trim() } : undefined)
  }

  function submitFollowUp() {
    if (!canFollow) return
    followScroll.current = true
    void send("ask", targetLanguage, { question: followUp.trim(), followUp: true })
  }

  useEffect(() => {
    if (!keyboardEnabled) return
    function keydown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.repeat || event.isComposing) return
      if (event.key === "Escape" && running) {
        event.preventDefault()
        void cancel()
        return
      }
      if (synthetic || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey) return
      const element = event.target instanceof HTMLElement ? event.target : null
      if (element?.closest("input, textarea, select, [contenteditable=true]")) return
      const next = modes[Number(event.key) - 1]
      if (/^[1-4]$/.test(event.key) && next && !running) {
        event.preventDefault()
        select(next.value)
      } else if (event.key === "Enter" && mode !== "ask" && canSend && !element?.closest("button, a, [tabindex]")) {
        event.preventDefault()
        submit()
      }
    }
    document.addEventListener("keydown", keydown)
    return () => document.removeEventListener("keydown", keydown)
  })

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-2">
      <div className="grid grid-cols-4 gap-1" role="group" aria-label="Analysis mode">
        {modes.map(({ value, label, Icon }, index) => (
          <Button key={value} type="button" variant={mode === value ? "default" : "outline"} aria-pressed={mode === value}
            title={`${label} (${index + 1})`} disabled={running} className="h-10 min-w-0 flex-col gap-0 px-1 text-[11px]" onClick={() => select(value)}>
            <Icon aria-hidden="true" size={15} />{label}
          </Button>
        ))}
      </div>
      {mode === "translate" && <label className="grid gap-1 text-xs">Target language (e.g. pl)
        <input className={fieldClass} value={targetLanguage} maxLength={35} disabled={running}
          onBlur={() => { if (targetLanguage.trim()) persist(mode, targetLanguage.trim()) }}
          onChange={(event) => setLanguage(event.target.value)} />
      </label>}
      {mode === "ask" && <label className="grid gap-1 text-xs">Question (Ctrl+Enter to send)
        <textarea className={fieldClass} rows={2} maxLength={2000} value={question} disabled={running} onChange={(event) => setQuestion(event.target.value)}
          onKeyDown={(event) => { if (event.ctrlKey && event.key === "Enter" && !event.nativeEvent.isComposing) { event.preventDefault(); if (!event.repeat) submit() } }} />
      </label>}
      <div className="flex flex-wrap gap-2">
        <Button type="button" className="flex-1" disabled={!canSend} onClick={submit}>{synthetic ? "Send synthetic image to Gemini" : "Send to Gemini"}</Button>
        {running && <Button type="button" variant="outline" disabled={cancelling} onClick={() => void cancel()}>Cancel response</Button>}
      </div>
      <p role="status" className="text-xs text-muted-foreground empty:hidden">
        {cancelling ? "Cancelling…" : responseStatus[result.phase]}{incomplete ? " Partial response is incomplete." : ""}
      </p>
      {preferenceError && <p role="alert" className="text-xs">{preferenceError}</p>}
      {result.error && <p role="alert" className="text-sm">{result.error}</p>}
      {result.historyWarning && <p role="alert" className="text-xs">{result.historyWarning}</p>}
      {cancelError && <p role="alert" className="text-sm">{cancelError}</p>}
      {(history.length > 0 || result.text) && (
        <div ref={responsePane} onScroll={(event) => {
          const pane = event.currentTarget
          followScroll.current = pane.scrollHeight - pane.scrollTop - pane.clientHeight < 32
        }} className="grid min-h-28 min-w-0 flex-1 content-start gap-2 overflow-y-auto rounded-md border border-border bg-background p-2" tabIndex={0} aria-label="Conversation">
          {history.map((turn, index) => (
            <section key={index} className="grid gap-2 border-b border-border pb-2">
              <p className="rounded bg-muted p-2 text-xs"><strong>You</strong> · {turn.question}</p>
              <p className="text-xs font-medium text-muted-foreground">Gemini</p>
              <ResponseMarkdown text={turn.text} />
            </section>
          ))}
          {result.question && <p className="rounded bg-muted p-2 text-xs wrap-anywhere"><strong>You</strong> · {result.question}</p>}
          {result.text && <section aria-label="Gemini response" className="grid min-w-0 gap-2">
            <p className="text-xs font-medium text-muted-foreground">Gemini</p>
            <ResponseMarkdown text={result.text} running={running} />
            {!running && <CopyText key={result.text} text={result.text} />}
          </section>}
        </div>
      )}
      {!synthetic && completeTurns > 0 && !running && (
        <div className="grid gap-1">
          <label className="grid gap-1 text-xs">Follow-up question (Ctrl+Enter to send)
            <textarea className={fieldClass} rows={2} value={followUp} maxLength={2000} disabled={completeTurns >= 6}
              onChange={(event) => setFollowUp(event.target.value)} onKeyDown={(event) => {
                if (event.ctrlKey && event.key === "Enter" && !event.nativeEvent.isComposing) { event.preventDefault(); if (!event.repeat) submitFollowUp() }
              }} />
          </label>
          <p className="text-[11px] text-muted-foreground">{completeTurns >= 6 ? "Conversation limit reached. Start another analysis." : restored ? "Follow-ups share the saved screenshot and restored conversation context with Gemini." : "Follow-ups share the reviewed image and completed conversation with Gemini."}</p>
          <Button type="button" variant="outline" disabled={!canFollow} onClick={submitFollowUp}>Send follow-up to Gemini</Button>
        </div>
      )}
    </div>
  )
}
