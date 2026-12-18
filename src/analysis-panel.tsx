import { writeText } from "@tauri-apps/plugin-clipboard-manager"
import { useState } from "react"
import Markdown from "react-markdown"
import { Button } from "@/components/ui/button"
import type { Mode } from "@/gemini-ipc"
import type { useAnalysis } from "@/use-analysis"

export const fieldClass = "min-w-0 rounded-md border border-border bg-background px-2 py-1.5 text-sm focus-visible:outline-2 focus-visible:outline-primary"
const textElements = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "ol", "ul", "li", "strong", "em", "blockquote", "pre", "code", "br", "hr"]

const responseStatus = {
  idle: "",
  sending: "Starting request…",
  streaming: "Receiving response…",
  done: "Response complete.",
  cancelled: "Response cancelled.",
  failed: "",
}

export function AnalysisPanel({
  analysis, defaultLanguage, disabled, synthetic = false,
}: {
  analysis: ReturnType<typeof useAnalysis>
  defaultLanguage: string
  disabled: boolean
  synthetic?: boolean
}) {
  const [mode, setMode] = useState<Mode>("explain")
  const [language, setLanguage] = useState<string>()
  const [copyStatus, setCopyStatus] = useState("")
  const { result, running, cancelling, cancelError, send, cancel } = analysis
  const targetLanguage = language ?? defaultLanguage
  const incomplete = result.text && (result.phase === "cancelled" || result.phase === "failed")

  async function copy() {
    try {
      await writeText(result.text)
      setCopyStatus("Response copied.")
    } catch {
      setCopyStatus("Could not copy the response. Try again.")
    }
  }

  return (
    <div className="grid min-w-0 gap-3">
      <div className="grid gap-2 min-[410px]:grid-cols-2">
        <label className="grid gap-1 text-sm">Analysis mode
          <select className={fieldClass} value={mode} disabled={running} onChange={(event) => setMode(event.target.value as Mode)}>
            <option value="explain">Explain</option>
            <option value="translate">Translate</option>
            <option value="fix_code">Fix Code</option>
          </select>
        </label>
        {mode === "translate" && <label className="grid gap-1 text-sm">Target language (e.g. pl)
          <input className={fieldClass} value={targetLanguage} maxLength={35} disabled={running}
            onChange={(event) => setLanguage(event.target.value)} />
        </label>}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button type="button" disabled={disabled || running || (mode === "translate" && !targetLanguage.trim())}
          onClick={() => { setCopyStatus(""); void send(mode, targetLanguage.trim()) }}>
          {synthetic ? "Send synthetic image to Gemini" : "Send to Gemini"}
        </Button>
        {running && <Button type="button" variant="outline" disabled={cancelling} onClick={() => void cancel()}>Cancel response</Button>}
      </div>
      <p role="status" className="text-sm text-muted-foreground empty:hidden">
        {cancelling ? "Cancelling…" : responseStatus[result.phase]}{incomplete ? " Partial response is incomplete." : ""}
      </p>
      {result.error && <p role="alert" className="text-sm">{result.error}</p>}
      {cancelError && <p role="alert" className="text-sm">{cancelError}</p>}
      {result.text && (
        <section aria-label="Gemini response" className="grid min-w-0 gap-2 rounded-md border border-border bg-background p-3">
          <div className="model-response min-w-0 text-sm">
            <Markdown skipHtml allowedElements={textElements} unwrapDisallowed>{result.text}</Markdown>
          </div>
          {!running && (
            <div className="flex flex-wrap items-center gap-2">
              <Button type="button" variant="outline" onClick={() => void copy()}>Copy response</Button>
              <span role="status" className="text-xs text-muted-foreground">{copyStatus}</span>
            </div>
          )}
        </section>
      )}
    </div>
  )
}
