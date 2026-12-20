import { useEffect, useState } from "react"
import { Maximize2, Minimize2, Scan, Trash2 } from "lucide-react"
import { AnalysisPanel } from "@/analysis-panel"
import { captureAgain, captureSmart, captureTranslation, captureErrorMessage, discardCapture, readCapture, readPreview, type PreviewMeta } from "@/capture-ipc"
import { Button } from "@/components/ui/button"
import { geminiError, readGeminiSettings, type GeminiView } from "@/gemini-ipc"
import { TranslationReview } from "@/translation-review"
import { useAnalysis } from "@/use-analysis"
import { useCaptureState } from "@/use-capture-state"

export function CapturePreview({ onRunningChange, visible = true, onCaptureChange }: {
  onRunningChange: (running: boolean) => void
  visible?: boolean
  onCaptureChange?: (hasCapture: boolean) => void
}) {
  const { state, failed } = useCaptureState(readCapture)
  const sessionId = state?.preview?.sessionId
  useEffect(() => { onCaptureChange?.(sessionId !== undefined) }, [sessionId, onCaptureChange])

  if (state?.error || failed) return <p role="alert" className="text-sm">{captureErrorMessage(state?.error)}</p>
  const preview = state?.preview
  return preview && <ReviewedCapture key={preview.sessionId} preview={preview} translation={state?.intent === "translation"} smart={state?.intent === "smart"} restored={state?.restored ?? undefined} onRunningChange={onRunningChange} visible={visible} />
}

function ReviewedCapture({ preview, onRunningChange, visible, restored, smart, translation }: {
  smart?: boolean; translation?: boolean
  preview: PreviewMeta
  restored?: { question: string; answer: string }[]
  onRunningChange: (running: boolean) => void
  visible: boolean
}) {
  const { sessionId } = preview
  const [url, setUrl] = useState<string>()
  const [imageReady, setImageReady] = useState(false)
  const [imageError, setImageError] = useState("")
  const [settings, setSettings] = useState<GeminiView>()
  const [settingsError, setSettingsError] = useState("")
  const [captureError, setCaptureError] = useState("")
  const [changing, setChanging] = useState(false)
  const [expanded, setExpanded] = useState(false)
  const [translating, setTranslating] = useState(false)
  const analysis = useAnalysis({ kind: "capture", captureSessionId: sessionId }, restored)

  const running = analysis.running || translating
  useEffect(() => {
    onRunningChange(running)
    return () => { if (running) onRunningChange(false) }
  }, [running, onRunningChange])

  useEffect(() => {
    let active = true
    let previewUrl: string | undefined
    void readPreview(sessionId).then((png) => {
      if (!active) return
      previewUrl = URL.createObjectURL(new Blob([png], { type: "image/png" }))
      setUrl(previewUrl)
    }).catch((cause) => { if (active) setImageError(captureErrorMessage(cause ?? "preview_failed")) })
    return () => {
      active = false
      if (previewUrl) URL.revokeObjectURL(previewUrl)
    }
  }, [sessionId])

  useEffect(() => {
    if (!visible) return
    let active = true
    setSettings(undefined)
    setSettingsError("")
    void readGeminiSettings().then(
      (view) => { if (active) setSettings(view) },
      (cause) => { if (active) setSettingsError(geminiError(cause)) },
    )
    return () => { active = false }
  }, [visible, sessionId])

  function changeCapture(change: () => Promise<void>) {
    setChanging(true)
    setCaptureError("")
    void change().catch((cause) => {
      setCaptureError(captureErrorMessage(cause))
      setChanging(false)
    })
  }

  const disabled = changing || running
  const problem = settingsError || (settings?.settingsError && geminiError(settings.settingsError))
    || (settings?.credentialStatus === "missing" && "Add a Gemini API key in Settings.")
    || (settings?.credentialStatus === "unavailable" && geminiError("vault_unavailable"))
    || (settings && !settings.preferences.modelId && "Save a Gemini model ID in Settings.")

  return (
    <section className="flex min-h-0 min-w-0 flex-1 flex-col gap-2" aria-labelledby="capture-heading">
      <div className="grid shrink-0 gap-2 rounded-lg border border-border bg-card p-2">
        <div className="flex items-center gap-2">
          {!expanded && url && <img className="size-14 shrink-0 rounded border border-border object-contain" src={url} alt="Selected screen region"
            onLoad={() => setImageReady(true)} onError={() => { setImageReady(false); setImageError(captureErrorMessage("preview_failed")) }} />}
          <div className="min-w-0 flex-1">
            <h2 id="capture-heading" className="text-xs font-semibold">{smart ? "Smart AI Overlay" : translation ? "Translate Overlay" : restored ? "Saved screenshot" : "Captured region"}</h2>
            <span className="text-xs tabular-nums text-muted-foreground">{preview.width} × {preview.height} px</span>
          </div>
          <Button type="button" variant="outline" className="size-8 p-0" title={expanded ? "Collapse preview" : "Expand preview"}
            aria-label={expanded ? "Collapse preview" : "Expand preview"} aria-expanded={expanded} disabled={!url} onClick={() => setExpanded(!expanded)}>
            {expanded ? <Minimize2 size={15} /> : <Maximize2 size={15} />}
          </Button>
          <Button type="button" variant="outline" className="size-8 p-0" aria-label="Capture again" title="Capture again" disabled={disabled} onClick={() => changeCapture(smart ? captureSmart : translation ? captureTranslation : captureAgain)}><Scan size={16} /></Button>
          <Button type="button" variant="outline" className="size-8 p-0" aria-label="Discard capture" title="Discard capture" disabled={disabled} onClick={() => changeCapture(() => discardCapture(sessionId))}><Trash2 size={15} /></Button>
        </div>
        {expanded && url && <img className="max-h-64 max-w-full justify-self-center rounded border border-border object-contain" src={url} alt="Selected screen region"
          onLoad={() => setImageReady(true)} onError={() => { setImageReady(false); setImageError(captureErrorMessage("preview_failed")) }} />}
        {imageError && <p role="alert" className="text-sm">{imageError}</p>}
        {!imageReady && !imageError && <p role="status" className="text-xs text-muted-foreground">Loading capture preview…</p>}
      </div>
      {captureError && <p role="alert" className="text-sm">{captureError}</p>}
      <div className="grid gap-1 text-[11px] text-muted-foreground">
        {settings?.preferences.modelId && <p className="wrap-anywhere">Gemini model <span className="font-medium text-foreground">{settings.preferences.modelId}</span></p>}
        {!translation && !smart && <p>{restored ? "Send to Gemini shares this saved screenshot with Google Gemini. A follow-up also shares completed conversation context." : "Send to Gemini shares this image with Google Gemini for analysis."}</p>}
      </div>
      {problem && <p role="alert" className="text-sm">{problem}</p>}
      {translation || smart ? settings && <TranslationReview smart={smart} sessionId={sessionId} language={settings.preferences.targetLanguage}
        disabled={changing || !imageReady || Boolean(problem)} running={translating} setRunning={setTranslating} /> :
      <AnalysisPanel analysis={analysis} defaultLanguage={settings?.preferences.targetLanguage ?? "en"}
        defaultMode={settings?.preferences.desktop?.lastMode} keyboardEnabled={visible} restored={Boolean(restored)}
        disabled={changing || !imageReady || !settings || Boolean(problem)} />}
    </section>
  )
}
