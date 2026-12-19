import { useState } from "react"
import { Button } from "@/components/ui/button"
import { fieldClass } from "@/analysis-panel"
import { clearHistory, defaultHistoryPreferences, historyError, removeHistoryScreenshots, saveHistoryPreferences, type HistoryPreferences } from "@/history-ipc"

export function HistorySettings({ preferences, disabled, refresh }: {
  preferences?: HistoryPreferences
  disabled: boolean
  refresh: () => Promise<unknown>
}) {
  const [draft, setDraft] = useState<HistoryPreferences>()
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState("")
  const [error, setError] = useState("")
  const [confirm, setConfirm] = useState<"clear" | "images">()
  const value = draft ?? preferences ?? defaultHistoryPreferences
  const blocked = disabled || busy

  async function act(action: () => Promise<void>, success: string) {
    if (blocked) return
    setBusy(true); setError(""); setMessage("")
    try { await action(); setConfirm(undefined); setMessage(success) }
    catch (cause) { setError(historyError(cause)) }
    finally { setBusy(false) }
  }

  return <section className="grid gap-2 rounded-lg border border-border bg-card p-3" aria-label="History and storage">
    <h2 className="text-sm font-semibold">History &amp; Storage</h2>
    <label className="flex items-center gap-2 text-sm">
      <input type="checkbox" checked={value.enabled} disabled={blocked} onChange={event => setDraft({ ...value, enabled: event.target.checked, saveScreenshots: event.target.checked && value.saveScreenshots })} />
      Save conversation history
    </label>
    <label className="flex items-center gap-2 text-sm">
      <input type="checkbox" checked={value.saveScreenshots} disabled={blocked || !value.enabled} onChange={event => setDraft({ ...value, saveScreenshots: event.target.checked })} />
      Save screenshots
    </label>
    <label className="grid gap-1 text-xs">Retention period
      <select className={fieldClass} value={value.retentionDays ?? "unlimited"} disabled={blocked || !value.enabled} onChange={event => {
        const days = event.target.value
        setDraft({ ...value, retentionDays: days === "unlimited" ? null : Number(days) as 7 | 30 | 90 })
      }}><option value={7}>7 days</option><option value={30}>30 days</option><option value={90}>90 days</option><option value="unlimited">Unlimited</option></select>
    </label>
    <Button type="button" variant="outline" disabled={blocked || !draft} onClick={() => void act(async () => {
      await saveHistoryPreferences(value)
      await refresh()
      setDraft(undefined)
    }, "History preferences saved.")}>Save history preferences</Button>
    <p className="text-xs text-muted-foreground">History and screenshots are stored locally only when enabled. Disabling storage stops new entries and keeps existing data. Privacy Mode protects compatible screen capture. History saving follows these preferences; SQLite storage is unencrypted.</p>
    <div className="flex flex-wrap gap-2">
      <Button type="button" variant="outline" disabled={blocked} onClick={() => setConfirm("images")}>Remove saved screenshots</Button>
      <Button type="button" variant="outline" disabled={blocked} onClick={() => setConfirm("clear")}>Clear all history</Button>
    </div>
    {confirm && <div className="grid gap-2 rounded-md border border-border p-2 text-xs">
      <p>{confirm === "images" ? "Remove all stored screenshots and keep conversation text?" : "Delete all stored conversations, messages and screenshots?"}</p>
      <div className="flex flex-wrap gap-2">
        <Button type="button" disabled={blocked} onClick={() => void act(confirm === "images" ? removeHistoryScreenshots : clearHistory, confirm === "images" ? "Saved screenshots removed." : "History cleared.")}>Confirm {confirm === "images" ? "remove" : "clear"}</Button>
        <Button type="button" variant="outline" disabled={blocked} onClick={() => setConfirm(undefined)}>Cancel</Button>
      </div>
    </div>}
    {message && <p role="status" className="text-xs">{message}</p>}
    {error && <p role="alert" className="text-xs">{error}</p>}
  </section>
}
