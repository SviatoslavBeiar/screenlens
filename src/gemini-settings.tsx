import { useEffect, useRef, useState, type ReactNode } from "react"
import { AnalysisPanel, fieldClass } from "@/analysis-panel"
import sampleImage from "@/assets/gemini-sample.png"
import { Button } from "@/components/ui/button"
import {
  enterGeminiKey, geminiError, readGeminiSettings,
  removeGeminiKey, saveGeminiPreferences, testGeminiConnection,
  type GeminiPreferences, type GeminiView,
} from "@/gemini-ipc"
import { useAnalysis } from "@/use-analysis"
import { readShortcutStatus, setCaptureShortcut, type CaptureIntent, type ShortcutStatus } from "@/assistant-ipc"
import { HistorySettings } from "@/history-settings"

const defaults: GeminiPreferences = { modelId: "", targetLanguage: "en" }
const credentials = { missing: "No API key stored", configured: "API key stored", unavailable: "Credential Manager unavailable" }

function ShortcutSettings({ disabled, intent = "capture" }: { disabled: boolean; intent?: CaptureIntent }) {
  const smart = intent === "smart"
  const translation = intent === "translation"
  const defaultKey = smart ? "A" : translation ? "T" : "S"
  const [status, setStatus] = useState<ShortcutStatus>()
  const [draft, setDraft] = useState("")
  const [pending, setPending] = useState(false)
  const [error, setError] = useState("")
  useEffect(() => {
    let active = true
    void readShortcutStatus(intent).then((value) => {
      if (active) { setStatus(value); setDraft(value.shortcut) }
    }, () => { if (active) setError("Could not read the shortcut.") })
    return () => { active = false }
  }, [intent])
  async function apply(value: string) {
    setPending(true)
    setError("")
    try {
      const updated = await setCaptureShortcut(value, intent)
      setStatus(updated)
      if (!updated.error) setDraft(updated.shortcut)
      else setError(updated.error === "invalid_shortcut" ? "Use Ctrl with Alt and/or Shift plus a letter or digit."
        : updated.error === "shortcut_save_failed" ? "Could not save the shortcut. The previous registration was restored."
          : "Shortcut unavailable. The previous working shortcut is retained if registered.")
    } catch { setError("Could not update the shortcut.") }
    finally { setPending(false) }
  }
  return <section className="grid gap-2 rounded-lg border border-border bg-card p-3" aria-label={smart ? "Smart shortcut" : translation ? "Translation shortcut" : "Capture shortcut"}>
    <h2 className="text-sm font-semibold">{smart ? "Smart AI Overlay shortcut" : translation ? "Translate Overlay shortcut" : "Global capture shortcut"}</h2>
    <p className="text-xs text-muted-foreground">{status ? `${status.shortcut} · ${status.registered ? "Registered" : "Unavailable"}` : "Checking shortcut…"}</p>
    <form className="grid gap-2" onSubmit={(event) => { event.preventDefault(); void apply(draft) }}>
      <div className="grid grid-cols-2 gap-2">
        <label className="grid gap-1 text-xs">{smart ? "Smart modifiers" : translation ? "Translation modifiers" : "Modifiers"}
          <select className={fieldClass} value={draft.slice(0, -2) || "Ctrl+Alt+Shift"} disabled={disabled || pending} onChange={(event) => setDraft(event.target.value + "+" + (draft.slice(-1) || defaultKey))}>
            <option>Ctrl+Alt+Shift</option><option>Ctrl+Shift</option><option>Ctrl+Alt</option>
          </select>
        </label>
        <label className="grid gap-1 text-xs">{smart ? "Smart key" : translation ? "Translation key" : "Key"}
          <select className={fieldClass} value={draft.slice(-1) || defaultKey} disabled={disabled || pending} onChange={(event) => setDraft((draft.slice(0, -2) || "Ctrl+Alt+Shift") + "+" + event.target.value)}>
            {Array.from("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", key => <option key={key}>{key}</option>)}
          </select>
        </label>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button type="submit" disabled={disabled || pending || !draft.trim()}>{smart ? "Apply smart shortcut" : translation ? "Apply translation shortcut" : "Apply shortcut"}</Button>
        <Button type="button" variant="outline" disabled={disabled || pending} onClick={() => void apply("Ctrl+Alt+Shift+" + defaultKey)}>{smart ? "Reset smart shortcut" : translation ? "Reset translation shortcut" : "Reset to default"}</Button>
      </div>
    </form>
    {error && <p role="alert" className="text-xs">{error}</p>}
  </section>
}

export function GeminiSettings({ close, privacySetting }: { close: () => void; privacySetting?: ReactNode }) {
  const [view, setView] = useState<GeminiView>()
  const [draft, setDraft] = useState<GeminiPreferences>()
  const [pending, setPending] = useState(false)
  const [status, setStatus] = useState("")
  const [error, setError] = useState("")
  const alive = useRef(false)
  const analysis = useAnalysis({ kind: "synthetic" })
  const preferences = draft ?? view?.preferences ?? defaults

  async function refresh() {
    const updated = await readGeminiSettings()
    if (alive.current) setView(updated)
    return updated
  }

  useEffect(() => {
    alive.current = true
    void refresh().catch((cause) => { if (alive.current) setError(geminiError(cause)) })
    return () => { alive.current = false }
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

  const disabled = pending || analysis.running
  const modelSaved = Boolean(view?.preferences.modelId) && !draft
  const ready = view?.credentialStatus === "configured" && modelSaved
  return (
    <section className="grid gap-4" aria-labelledby="gemini-heading">
      <header className="flex items-center justify-between gap-2">
        <h1 id="gemini-heading" className="text-lg font-semibold">Settings</h1>
        <Button type="button" variant="outline" onClick={close}>Back</Button>
      </header>
      {privacySetting}
      <HistorySettings preferences={view?.preferences.history} disabled={disabled || !view} refresh={refresh} />
      <ShortcutSettings disabled={disabled} />
      <ShortcutSettings intent="translation" disabled={disabled} />
      <ShortcutSettings intent="smart" disabled={disabled} />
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
      {status && <p role="status" className="text-sm">{status}</p>}
      {error && <p role="alert" className="text-sm">{error}</p>}
      <section className="grid gap-2 rounded-lg border border-border bg-card p-3" aria-label="Synthetic image verification">
        <p className="text-sm">Developer verification sends the bundled sample image to Gemini.</p>
        <img src={sampleImage} alt="Synthetic sample showing a JavaScript function with a subtraction bug" className="max-h-36 w-full rounded object-contain" />
        <AnalysisPanel analysis={analysis} defaultLanguage={view?.preferences.targetLanguage ?? defaults.targetLanguage}
          disabled={disabled || !ready} synthetic />
      </section>
    </section>
  )
}
