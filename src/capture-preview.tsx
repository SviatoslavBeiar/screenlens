import { useEffect, useState } from "react"
import { AnalysisPanel } from "@/analysis-panel"
import { captureAgain, captureErrorMessage, discardCapture, readCapture, readPreview, type PreviewMeta } from "@/capture-ipc"
import { Button } from "@/components/ui/button"
import { geminiError, readGeminiSettings, type GeminiView } from "@/gemini-ipc"
import { useAnalysis } from "@/use-analysis"
import { useCaptureState } from "@/use-capture-state"

export function CapturePreview({ onRunningChange }: { onRunningChange: (running: boolean) => void }) {
  const { state, failed } = useCaptureState(readCapture)

  if (state?.error || failed) return <p role="alert" className="text-sm">{captureErrorMessage(state?.error)}</p>
  const preview = state?.preview
  return preview && <ReviewedCapture key={preview.sessionId} preview={preview} onRunningChange={onRunningChange} />
}

function ReviewedCapture({ preview, onRunningChange }: {
  preview: PreviewMeta
  onRunningChange: (running: boolean) => void
}) {
  const { sessionId } = preview
  const [url, setUrl] = useState<string>()
  const [imageReady, setImageReady] = useState(false)
  const [imageError, setImageError] = useState("")
  const [settings, setSettings] = useState<GeminiView>()
  const [settingsError, setSettingsError] = useState("")
  const [captureError, setCaptureError] = useState("")
  const [changing, setChanging] = useState(false)
  const analysis = useAnalysis({ kind: "capture", captureSessionId: sessionId })

  useEffect(() => {
    onRunningChange(analysis.running)
    return () => { if (analysis.running) onRunningChange(false) }
  }, [analysis.running, onRunningChange])

  useEffect(() => {
    let active = true
    let previewUrl: string | undefined
    void readPreview(sessionId).then((png) => {
      if (!active) return
      previewUrl = URL.createObjectURL(new Blob([png], { type: "image/png" }))
      setUrl(previewUrl)
    }).catch((cause) => { if (active) setImageError(captureErrorMessage(cause ?? "preview_failed")) })
    void readGeminiSettings().then(
      (view) => { if (active) setSettings(view) },
      (cause) => { if (active) setSettingsError(geminiError(cause)) },
    )
    return () => {
      active = false
      if (previewUrl) URL.revokeObjectURL(previewUrl)
    }
  }, [sessionId])

  function changeCapture(change: () => Promise<void>) {
    setChanging(true)
    setCaptureError("")
    void change().catch((cause) => {
      setCaptureError(captureErrorMessage(cause))
      setChanging(false)
    })
  }

  const disabled = changing || analysis.running
  const problem = settingsError || (settings?.settingsError && geminiError(settings.settingsError))
    || (settings?.credentialStatus === "missing" && "Add a Gemini API key in Settings.")
    || (settings?.credentialStatus === "unavailable" && geminiError("vault_unavailable"))
    || (settings && !settings.preferences.modelId && "Save a Gemini model ID in Settings.")

  return (
    <section className="grid min-w-0 gap-3 rounded-lg border border-border bg-card p-3" aria-labelledby="capture-heading">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 id="capture-heading" className="text-sm font-semibold">Captured region</h2>
        <span className="text-xs tabular-nums text-muted-foreground">{preview.width} × {preview.height} px</span>
      </div>
      {url && <img className="max-h-56 max-w-full justify-self-center rounded border border-border object-contain" src={url} alt="Selected screen region"
        onLoad={() => setImageReady(true)} onError={() => { setImageReady(false); setImageError(captureErrorMessage("preview_failed")) }} />}
      {imageError && <p role="alert" className="text-sm">{imageError}</p>}
      {!imageReady && !imageError && <p role="status" className="text-sm text-muted-foreground">Loading capture preview…</p>}
      <div className="flex flex-wrap gap-2">
        <Button type="button" variant="outline" disabled={disabled} onClick={() => changeCapture(captureAgain)}>Capture again</Button>
        <Button type="button" variant="outline" disabled={disabled} onClick={() => changeCapture(() => discardCapture(sessionId))}>Discard capture</Button>
      </div>
      {captureError && <p role="alert" className="text-sm">{captureError}</p>}
      <div className="grid gap-1 border-t border-border pt-3 text-xs text-muted-foreground">
        {settings?.preferences.modelId && <p className="wrap-anywhere">Gemini model <span className="font-medium text-foreground">{settings.preferences.modelId}</span></p>}
        <p>Send to Gemini shares this image with Google Gemini for analysis.</p>
      </div>
      {problem && <p role="alert" className="text-sm">{problem}</p>}
      <AnalysisPanel analysis={analysis} defaultLanguage={settings?.preferences.targetLanguage ?? "en"}
        disabled={changing || !imageReady || !settings || Boolean(problem)} />
    </section>
  )
}
