import { Aperture, CircleAlert, Keyboard, Pin, PinOff, Settings } from "lucide-react"
import { useCallback, useEffect, useState } from "react"
import { dismissAssistant, readShortcutStatus, retryShortcut, setPin, type ShortcutStatus } from "@/assistant-ipc"
import { Button } from "@/components/ui/button"
import { CapturePreview } from "@/capture-preview"
import { onDismissGeminiSettings, onOpenGeminiSettings, readGeminiSettings, geminiError } from "@/gemini-ipc"
import { captureAgain } from "@/capture-ipc"
import { GeminiSettings } from "@/gemini-settings"

export function Assistant() {
  const [status, setStatus] = useState<ShortcutStatus>()
  const [failed, setFailed] = useState(false)
  const [retrying, setRetrying] = useState(false)
  const [settings, setSettings] = useState(false)
  const [analyzing, setAnalyzing] = useState(false)
  const [hasCapture, setHasCapture] = useState(false)
  const [pinned, setPinned] = useState(true)
  const [pinPending, setPinPending] = useState(false)
  const [actionError, setActionError] = useState("")

  const captureChanged = useCallback((present: boolean) => {
    setHasCapture(present)
    if (present) setSettings(false)
  }, [])

  useEffect(() => {
    let active = true
    void readShortcutStatus().then(
      (result) => { if (active) setStatus(result) },
      () => { if (active) setFailed(true) },
    )
    void readGeminiSettings().then(
      (view) => { if (active) setPinned(view.preferences.desktop?.pinned ?? true) },
      () => {},
    )
    return () => { active = false }
  }, [settings])

  useEffect(() => {
    const open = onOpenGeminiSettings(() => setSettings(true))
    const dismiss = onDismissGeminiSettings(() => setSettings(false))
    return () => {
      void open.then((stop) => stop()).catch(() => {})
      void dismiss.then((stop) => stop()).catch(() => {})
    }
  }, [])

  useEffect(() => {
    const keydown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.defaultPrevented && !event.isComposing && !analyzing) {
        event.preventDefault()
        void dismissAssistant().catch((cause) => setActionError(geminiError(cause)))
      }
    }
    window.addEventListener("keydown", keydown)
    return () => window.removeEventListener("keydown", keydown)
  }, [analyzing])

  async function togglePin() {
    setPinPending(true)
    setActionError("")
    try { await setPin(!pinned); setPinned(!pinned) }
    catch (cause) { setActionError(geminiError(cause)) }
    finally { setPinPending(false) }
  }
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
    <main className="flex h-dvh min-h-0 flex-col gap-2 overflow-y-auto p-2.5">
      {settings ? <GeminiSettings close={() => setSettings(false)} /> : <header className="flex shrink-0 items-center gap-2">
        <div className="grid size-8 place-items-center rounded-lg bg-primary text-primary-foreground">
          <Aperture aria-hidden="true" size={19} />
        </div>
        <div className="min-w-0">
          <h1 className="text-base font-semibold tracking-tight">ScreenLens</h1>
        </div>
        <Button type="button" variant={pinned ? "default" : "outline"} className="ml-auto size-8 p-0" aria-label="Always on top" aria-pressed={pinned}
          title={pinned ? "Unpin (disable always on top)" : "Pin (always on top)"} disabled={pinPending} onClick={() => void togglePin()}>
          {pinned ? <Pin size={16} /> : <PinOff size={16} />}
        </Button>
        <Button type="button" variant="outline" className="size-8 p-0" aria-label="Settings" title="Settings" disabled={analyzing} onClick={() => setSettings(true)}><Settings size={16} /></Button>
      </header>}
      {actionError && <p role="alert" className="text-xs">{actionError}</p>}
      <div className={settings ? "hidden" : "flex min-h-0 flex-1 flex-col gap-2"}>
      <CapturePreview onRunningChange={setAnalyzing} visible={!settings} onCaptureChange={captureChanged} />
      {(!hasCapture || failed || status?.registered === false) && <>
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
      {!hasCapture && <Button type="button" onClick={() => void captureAgain().catch((cause) => setActionError(geminiError(cause)))}>Capture region</Button>}
      {!hasCapture && <p className="text-xs text-muted-foreground">Close to return to the tray. Choose Quit from the tray menu to exit.</p>}
      </>}
      </div>
    </main>
  )
}
