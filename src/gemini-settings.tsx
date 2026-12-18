import { useEffect, useRef, useState } from "react"
import { AnalysisPanel, fieldClass } from "@/analysis-panel"
import sampleImage from "@/assets/gemini-sample.png"
import { Button } from "@/components/ui/button"
import {
  enterGeminiKey, geminiError, readGeminiSettings,
  removeGeminiKey, saveGeminiPreferences, testGeminiConnection,
  type GeminiPreferences, type GeminiView,
} from "@/gemini-ipc"
import { useAnalysis } from "@/use-analysis"

const defaults: GeminiPreferences = { modelId: "", targetLanguage: "en" }
const credentials = { missing: "No API key stored", configured: "API key stored", unavailable: "Credential Manager unavailable" }

export function GeminiSettings({ close }: { close: () => void }) {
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
