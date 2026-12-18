import { Aperture, CircleAlert, Keyboard } from "lucide-react"
import { useEffect, useState } from "react"
import { readShortcutStatus, retryShortcut, type ShortcutStatus } from "@/assistant-ipc"
import { Button } from "@/components/ui/button"
import { CapturePreview } from "@/capture-preview"
import { onDismissGeminiSettings, onOpenGeminiSettings } from "@/gemini-ipc"
import { GeminiSettings } from "@/gemini-settings"

export function Assistant() {
  const [status, setStatus] = useState<ShortcutStatus>()
  const [failed, setFailed] = useState(false)
  const [retrying, setRetrying] = useState(false)
  const [settings, setSettings] = useState(false)
  const [analyzing, setAnalyzing] = useState(false)

  useEffect(() => {
    let active = true
    void readShortcutStatus().then(
      (result) => { if (active) setStatus(result) },
      () => { if (active) setFailed(true) },
    )
    return () => { active = false }
  }, [])

  useEffect(() => {
    const open = onOpenGeminiSettings(() => setSettings(true))
    const dismiss = onDismissGeminiSettings(() => setSettings(false))
    return () => {
      void open.then((stop) => stop()).catch(() => {})
      void dismiss.then((stop) => stop()).catch(() => {})
    }
  }, [])

  async function handleRetry() {
    setRetrying(true)
    setFailed(false)
    try {
      setStatus(await retryShortcut())
    } catch {
      setFailed(true)
    } finally {
      setRetrying(false)
    }
  }

  return (
    <main className="mx-auto grid max-w-xl gap-3 p-3 min-[410px]:p-4">
      {settings ? <GeminiSettings close={() => setSettings(false)} /> : <>
      <header className="flex items-center gap-3">
        <div className="grid size-10 place-items-center rounded-lg bg-primary text-primary-foreground">
          <Aperture aria-hidden="true" size={22} />
        </div>
        <div className="min-w-0">
          <h1 className="text-xl font-semibold tracking-tight">ScreenLens</h1>
        </div>
        <Button type="button" variant="outline" className="ml-auto" disabled={analyzing} onClick={() => setSettings(true)}>Settings</Button>
      </header>

      <CapturePreview onRunningChange={setAnalyzing} />
      <section className="rounded-lg border border-border bg-card p-4" aria-labelledby="shortcut-heading">
        <h2 id="shortcut-heading" className="flex items-center gap-2 text-sm font-semibold">
          <Keyboard aria-hidden="true" size={16} /> Global shortcut
        </h2>
        {status && <kbd className="mt-3 inline-block rounded border border-border bg-muted px-2 py-1 text-xs">{status.shortcut}</kbd>}
        {failed && <p role="alert" className="mt-3 text-sm">Windows shortcut status could not be loaded.</p>}
        {!failed && (
          <p role="status" className="mt-3 flex items-start gap-2 text-sm text-muted-foreground">
            {status?.registered === false && <CircleAlert aria-hidden="true" size={16} className="mt-0.5 shrink-0" />}
            {retrying || !status ? "Checking the shortcut…" : status.registered
              ? "Ready. This shortcut starts a capture from another app."
              : "Shortcut unavailable. If another app uses it, release the shortcut and retry. Capture is still available from the system tray."}
          </p>
        )}
        {(failed || status?.registered === false || retrying) && (
          <Button className="mt-4" type="button" variant="outline" disabled={retrying} onClick={handleRetry}>
            {retrying ? "Retrying…" : "Retry shortcut"}
          </Button>
        )}
      </section>
      <p className="text-xs text-muted-foreground">Close this window to return to the tray. To exit ScreenLens, choose Quit from the tray menu.</p>
      </>}
    </main>
  )
}
