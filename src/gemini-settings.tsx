import { useEffect, useRef, useState } from "react"
import sampleImage from "@/assets/gemini-sample.png"
import { Button } from "@/components/ui/button"
import {
  cancelSyntheticAnalysis, enterGeminiKey, geminiError, readGeminiSettings,
  removeGeminiKey, saveGeminiPreferences, sendSyntheticImage, testGeminiConnection,
  type GeminiPreferences, type GeminiView, type Mode, type Ticket,
} from "@/gemini-ipc"

const fieldClass = "min-w-0 rounded-md border border-border bg-background px-2 py-1.5 text-sm focus-visible:outline-2 focus-visible:outline-primary"
const defaults: GeminiPreferences = { modelId: "", targetLanguage: "en" }
const credentials = { missing: "No API key stored", configured: "API key stored", unavailable: "Credential Manager unavailable" }

export function GeminiSettings({ close }: { close: () => void }) {
  const [view, setView] = useState<GeminiView>()
  const [draft, setDraft] = useState<GeminiPreferences>()
  const [mode, setMode] = useState<Mode>("explain")
  const [pending, setPending] = useState(false)
  const [running, setRunning] = useState(false)
  const [cancelling, setCancelling] = useState(false)
  const [status, setStatus] = useState("")
  const [error, setError] = useState("")
  const [output, setOutput] = useState("")
  const active = useRef<Ticket>(undefined)
  const alive = useRef(false)
  const preferences = draft ?? view?.preferences ?? defaults

  async function refresh() {
    const updated = await readGeminiSettings()
    if (alive.current) setView(updated)
    return updated
  }

  useEffect(() => {
    alive.current = true
    void refresh().catch((cause) => { if (alive.current) setError(geminiError(cause)) })
    return () => {
      alive.current = false
      if (active.current) void cancelSyntheticAnalysis(active.current).catch(() => {})
      active.current = undefined
    }
  }, [])

  async function act(action: () => Promise<void>, success?: string) {
    setPending(true)
    setError("")
    setStatus("")
    try {
      await action()
      await refresh()
      if (success) setStatus(success)
    } catch (cause) {
      setError(geminiError(cause))
    } finally {
      setPending(false)
    }
  }

  function finish() {
    active.current = undefined
    setRunning(false)
    setCancelling(false)
    void refresh().catch((cause) => setError(geminiError(cause)))
  }

  function send() {
    if (!view || active.current) return
    const ticket = { sessionId: view.sessionId, requestId: view.nextRequestId }
    active.current = ticket
    setOutput("")
    setError("")
    setStatus("Sending the synthetic image to Gemini…")
    setRunning(true)
    void sendSyntheticImage(ticket, mode, (event) => {
      if (!alive.current || active.current !== ticket || event.sessionId !== ticket.sessionId || event.requestId !== ticket.requestId) return
      switch (event.kind) {
        case "delta": setOutput((text) => text + event.text); setStatus("Receiving response…"); return
        case "done": setStatus("Response complete."); break
        case "cancelled": setStatus("Cancelled. Any visible answer is incomplete."); break
        case "error": setStatus(""); setError(geminiError(event.code)); break
      }
      finish()
    }).catch((cause) => {
      if (alive.current && active.current === ticket) {
        setStatus("")
        setError(geminiError(cause))
        finish()
      }
    })
  }

  function cancel() {
    const ticket = active.current
    if (!ticket) return
    setCancelling(true)
    void cancelSyntheticAnalysis(ticket).catch((cause) => {
      if (active.current === ticket) {
        setError(geminiError(cause))
        setCancelling(false)
      }
    })
  }

  const disabled = pending || running
  const modelSaved = Boolean(view?.preferences.modelId) && !draft
  const ready = view?.credentialStatus === "configured" && modelSaved
  return (
    <section className="grid gap-4" aria-labelledby="gemini-heading">
      <header className="flex items-center justify-between gap-2">
        <h1 id="gemini-heading" className="text-xl font-semibold">Gemini settings</h1>
        <Button type="button" variant="outline" onClick={close}>Back</Button>
      </header>
      <div className="grid gap-2 rounded-lg border border-border bg-card p-3">
        <p role="status" className="text-sm">{view ? credentials[view.credentialStatus] : "Checking Credential Manager…"}</p>
        <div className="flex flex-wrap gap-2">
          <Button type="button" disabled={disabled || !view || view.credentialStatus === "unavailable"} onClick={() => void act(enterGeminiKey)}>
            {view?.credentialStatus === "configured" ? "Replace API key" : "Add API key"}
          </Button>
          {view?.credentialStatus === "configured" && <Button type="button" variant="outline" disabled={disabled} onClick={() => void act(removeGeminiKey, "API key removed.")}>Remove API key</Button>}
        </div>
      </div>
      <form className="grid gap-2" onSubmit={(event) => {
        event.preventDefault()
        void act(async () => { await saveGeminiPreferences(preferences); setDraft(undefined) }, "Gemini preferences saved.")
      }}>
        <label className="grid gap-1 text-sm">Gemini model ID
          <input className={fieldClass} placeholder="Enter a model ID from your Gemini project" maxLength={135}
            value={preferences.modelId} disabled={disabled} onChange={(event) => setDraft({ ...preferences, modelId: event.target.value })} />
        </label>
        <label className="grid gap-1 text-sm">Translation language
          <input className={fieldClass} placeholder="en" maxLength={35} required
            value={preferences.targetLanguage} disabled={disabled} onChange={(event) => setDraft({ ...preferences, targetLanguage: event.target.value })} />
        </label>
        <div className="flex flex-wrap gap-2">
          <Button type="submit" variant="outline" disabled={disabled || !draft}>Save preferences</Button>
          <Button type="button" variant="outline" disabled={disabled || !modelSaved}
            onClick={() => void act(testGeminiConnection, "Connected. Gemini lists this model for content generation.")}>Test connection</Button>
        </div>
      </form>
      {view?.settingsError && <p role="alert" className="text-sm">{geminiError(view.settingsError)}</p>}
      <section className="grid gap-2 rounded-lg border border-border bg-card p-3" aria-label="Synthetic image verification">
        <p className="text-sm">This test sends the bundled sample image to Gemini. Your screen captures stay local.</p>
        <img src={sampleImage} alt="Synthetic sample showing a JavaScript function with a subtraction bug" className="max-h-36 w-full rounded object-contain" />
        <label className="grid gap-1 text-sm">Analysis mode
          <select className={fieldClass} value={mode} disabled={running} onChange={(event) => setMode(event.target.value as Mode)}>
            <option value="explain">Explain</option><option value="translate">Translate</option><option value="fix_code">Fix Code</option>
          </select>
        </label>
        <div className="flex flex-wrap gap-2">
          <Button type="button" disabled={disabled || !ready} onClick={send}>Send synthetic image to Gemini</Button>
          {running && <Button type="button" variant="outline" disabled={cancelling} onClick={cancel}>Cancel response</Button>}
        </div>
        {status && <p role="status" className="text-sm">{status}</p>}
        {error && <p role="alert" className="text-sm">{error}</p>}
        {output && <pre aria-label="Gemini response" className="max-h-52 overflow-auto whitespace-pre-wrap break-words rounded border border-border p-2 text-sm">{output}</pre>}
      </section>
    </section>
  )
}
