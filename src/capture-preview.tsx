import { useEffect, useState } from "react"
import { captureErrorMessage, discardCapture, readCapture, readPreview } from "@/capture-ipc"
import { Button } from "@/components/ui/button"
import { useCaptureState } from "@/use-capture-state"

export function CapturePreview() {
  const { state, failed } = useCaptureState(readCapture)
  const sessionId = state?.preview?.sessionId
  const [image, setImage] = useState<{ sessionId: number; url: string }>()
  const [failedImage, setFailedImage] = useState<number>()

  useEffect(() => {
    if (sessionId === undefined) return
    let active = true
    let url: string | undefined
    void readPreview(sessionId).then((png) => {
      if (!active) return
      url = URL.createObjectURL(new Blob([png], { type: "image/png" }))
      setImage({ sessionId, url })
    }, () => { if (active) setFailedImage(sessionId) })
    return () => { active = false; if (url) URL.revokeObjectURL(url) }
  }, [sessionId])

  if (state?.error || failed) return <p role="alert" className="text-sm">{captureErrorMessage(state?.error)}</p>
  const preview = state?.preview
  if (!preview) return null
  const src = preview.sessionId === image?.sessionId ? image.url : undefined

  return (
    <section className="grid gap-3 rounded-lg border border-border bg-card p-4" aria-labelledby="capture-heading">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 id="capture-heading" className="text-sm font-semibold">Captured region</h2>
        <span className="text-xs tabular-nums text-muted-foreground">{preview.width} × {preview.height} px</span>
      </div>
      {src && <img className="max-h-64 max-w-full justify-self-center rounded border border-border object-contain" src={src} alt="Selected screen region" />}
      {failedImage === sessionId && <p role="alert" className="text-sm">The capture preview could not be loaded.</p>}
      <div className="flex flex-wrap items-center gap-3">
        <Button type="button" variant="outline" onClick={() => {
          void discardCapture(preview.sessionId).catch(() => setFailedImage(preview.sessionId))
        }}>Discard capture</Button>
        <p className="text-xs text-muted-foreground">Use the shortcut or tray Capture to select again.</p>
      </div>
    </section>
  )
}
