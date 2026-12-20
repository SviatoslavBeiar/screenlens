import { Aperture, ScanSearch, Languages, CircleAlert, Eye, EyeOff, History, Keyboard, Pin, PinOff, Settings } from "lucide-react"
import { useCallback, useEffect, useRef, useState } from "react"
import { dismissAssistant, readPrivacyStatus, readShortcutStatus, retryShortcut, setPin, setPrivacyMode, signalAssistantReady, type PrivacyStatus, type ShortcutStatus } from "@/assistant-ipc"
import { Button } from "@/components/ui/button"
import { CapturePreview } from "@/capture-preview"
import { onDismissGeminiSettings, onOpenGeminiSettings, readGeminiSettings, geminiError } from "@/gemini-ipc"
import { captureAgain, captureSmart, captureTranslation, captureErrorMessage } from "@/capture-ipc"
import { GeminiSettings } from "@/gemini-settings"
import { HistoryView } from "@/history-view"

function privacyEnabled(privacy: PrivacyStatus | undefined) {
  return privacy?.state === "excluded" || privacy?.state === "monitor_only"
}

function privacyLabel(privacy: PrivacyStatus | undefined) {
  switch (privacy?.state) {
    case "off": return "Privacy Mode off"
    case "excluded": return "Privacy Mode on"
    case "monitor_only": return "Privacy Mode on · window content may appear blank"
    case "unknown": return "Privacy status unconfirmed"
    case "unsupported": return "Privacy Mode unavailable"
    default: return "Checking Privacy Mode…"
  }
}

function privacyError(privacy: PrivacyStatus | undefined) {
  switch (privacy?.error) {
    case "native_failed": return "Windows could not apply the requested Privacy Mode. Current status is shown above."
    case "save_failed": return "Could not save your Privacy Mode preference. Current status is shown above."
    case "unconfirmed": return "Windows could not confirm the window's capture protection."
    default: return ""
  }
}

function PrivacyToggle({ privacy, pending, toggle, compact = false }: {
  privacy: PrivacyStatus | undefined
  pending: boolean
  toggle: () => void
  compact?: boolean
}) {
  const enabled = privacyEnabled(privacy)
  const unknown = privacy?.state === "unknown"
  const turnOff = enabled || (unknown && privacy.requested)
  const Icon = enabled ? EyeOff : Eye
  return <Button type="button" variant={enabled ? "default" : "outline"}
    className={compact ? "size-8 p-0" : undefined} aria-label="Privacy Mode"
    aria-pressed={unknown ? "mixed" : enabled} disabled={pending || !privacy || privacy.state === "unsupported"}
    title={turnOff ? "Disable Privacy Mode" : "Enable Privacy Mode"} onClick={toggle}>
    <Icon aria-hidden="true" size={16} />{!compact && (turnOff ? "Turn off" : "Turn on")}
  </Button>
}

export function Assistant() {
  const [status, setStatus] = useState<ShortcutStatus>()
  const [failed, setFailed] = useState(false)
  const [retrying, setRetrying] = useState(false)
  const [settings, setSettings] = useState(false)
  const [historyOpen, setHistoryOpen] = useState(false)
  const [analyzing, setAnalyzing] = useState(false)
  const [hasCapture, setHasCapture] = useState(false)
  const [pinned, setPinned] = useState(true)
  const [pinPending, setPinPending] = useState(false)
  const [actionError, setActionError] = useState("")
  const [privacy, setPrivacy] = useState<PrivacyStatus>()
  const [privacyPending, setPrivacyPending] = useState(false)
  const privacyBusy = useRef(false)
  const privacyRevision = useRef(0)

  const captureChanged = useCallback((present: boolean) => {
    setHasCapture(present)
    if (present) { setSettings(false); setHistoryOpen(false) }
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
    let active = true
    const refresh = () => {
      if (privacyBusy.current) return
      const revision = ++privacyRevision.current
      void readPrivacyStatus().then(
        (result) => { if (active && revision === privacyRevision.current) setPrivacy(result) },
        () => {
          if (active && revision === privacyRevision.current) {
            setPrivacy((previous) => ({ state: "unknown", requested: previous?.requested ?? false, error: "unconfirmed" }))
          }
        },
      )
    }
    refresh()
    window.addEventListener("focus", refresh)
    return () => { active = false; window.removeEventListener("focus", refresh) }
  }, [])

  useEffect(() => {
    let active = true
    const open = onOpenGeminiSettings(() => { if (active) { setSettings(true); setHistoryOpen(false) } })
    const dismiss = onDismissGeminiSettings(() => { if (active) { setSettings(false); setHistoryOpen(false) } })
    // Effects run after React commits the assistant. Register window listeners
    // before notifying Rust so a queued tray Settings request cannot be missed.
    void Promise.allSettled([open, dismiss]).then(async (results) => {
      if (!active) return
      if (results.some((result) => result.status === "rejected")) {
        console.error("ScreenLens assistant event registration failed.")
        setActionError("Some window controls could not be initialized. Reopen ScreenLens to retry.")
      }
      try {
        await signalAssistantReady()
      } catch {
        console.error("ScreenLens assistant readiness IPC failed.")
        if (active) setActionError("ScreenLens could not complete window initialization.")
      }
    })
    return () => {
      active = false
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
  async function togglePrivacy() {
    if (!privacy || privacyBusy.current || privacy.state === "unsupported") return
    const enabled = privacy.state === "unknown" ? privacy.requested : privacyEnabled(privacy)
    privacyBusy.current = true
    ++privacyRevision.current
    setPrivacyPending(true)
    setActionError("")
    try {
      setPrivacy(await setPrivacyMode(!enabled))
    } catch {
      try { setPrivacy(await readPrivacyStatus()) }
      catch { setPrivacy({ state: "unknown", requested: privacy.requested, error: "unconfirmed" }) }
      setActionError("Could not update Privacy Mode. Check the current protection status.")
    } finally { privacyBusy.current = false; setPrivacyPending(false) }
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
      {settings ? <GeminiSettings close={() => setSettings(false)} privacySetting={
        <section className="grid gap-2 rounded-lg border border-border bg-card p-3" aria-label="Privacy Mode settings">
          <div className="flex items-center justify-between gap-2">
            <div className="grid gap-1">
              <h2 className="text-sm font-semibold">Privacy Mode</h2>
              <p role="status" className="text-xs text-muted-foreground">{privacyLabel(privacy)}</p>
            </div>
            <PrivacyToggle privacy={privacy} pending={privacyPending} toggle={() => void togglePrivacy()} />
          </div>
          <p className="text-xs text-muted-foreground">Uses Windows window protection for compatible capture and screen-sharing methods. Some capture methods can still show the assistant.</p>
          {privacyError(privacy) && <p role="alert" className="text-xs">{privacyError(privacy)}</p>}
        </section>
      } /> : historyOpen ? <HistoryView close={() => setHistoryOpen(false)} /> : <header className="flex shrink-0 items-center gap-2">
        <div className="grid size-8 place-items-center rounded-lg bg-primary text-primary-foreground">
          <Aperture aria-hidden="true" size={19} />
        </div>
        <div className="min-w-0 truncate">
          <h1 className="text-base font-semibold tracking-tight">ScreenLens</h1>
        </div>
        <Button type="button" variant={pinned ? "default" : "outline"} className="ml-auto size-8 p-0" aria-label="Always on top" aria-pressed={pinned}
          title={pinned ? "Unpin (disable always on top)" : "Pin (always on top)"} disabled={pinPending} onClick={() => void togglePin()}>
          {pinned ? <Pin size={16} /> : <PinOff size={16} />}
        </Button>
        <PrivacyToggle privacy={privacy} pending={privacyPending} toggle={() => void togglePrivacy()} compact />
        <Button type="button" variant="outline" className="size-8 p-0" title="Translate Overlay" aria-label="Translate Overlay" disabled={analyzing}
          onClick={() => { setActionError(""); void captureTranslation().catch(cause => setActionError(captureErrorMessage(cause))) }}><Languages size={16} /></Button>
        <Button type="button" variant="outline" className="size-8 p-0" title="Smart AI Overlay" aria-label="Smart AI Overlay" disabled={analyzing}
          onClick={() => { setActionError(""); void captureSmart().catch(cause => setActionError(captureErrorMessage(cause))) }}><ScanSearch size={16} /></Button>
        <Button type="button" variant="outline" className="size-8 p-0" aria-label="History" title="History" disabled={analyzing} onClick={() => setHistoryOpen(true)}><History size={16} /></Button>
        <Button type="button" variant="outline" className="size-8 p-0" aria-label="Settings" title="Settings" disabled={analyzing} onClick={() => setSettings(true)}><Settings size={16} /></Button>
      </header>}
      {!settings && (privacyEnabled(privacy) || privacy?.state === "unknown" || privacy?.state === "unsupported") &&
        <p role="status" className="text-xs text-primary">{privacyLabel(privacy)}</p>}
      {!settings && privacyError(privacy) && <p role="alert" className="text-xs">{privacyError(privacy)}</p>}
      {actionError && <p role="alert" className="text-xs">{actionError}</p>}
      <div className={settings || historyOpen ? "hidden" : "flex min-h-0 flex-1 flex-col gap-2"}>
      <CapturePreview onRunningChange={setAnalyzing} visible={!settings && !historyOpen} onCaptureChange={captureChanged} />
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
