import { useEffect, useState } from "react"
import { ResponseMarkdown, CopyText, fieldClass } from "@/analysis-panel"
import { Button } from "@/components/ui/button"
import {
  clearHistory, deleteHistory, historyDetail, historyError, historyImage, listHistory, renameHistory, restoreHistory,
  type HistoryDetail, type HistorySummary,
} from "@/history-ipc"

const pageSize = 20
const modeLabels = { explain: "Explain", translate: "Translate", fix_code: "Fix Code", ask: "Ask" }
const date = (timestamp: number) => new Date(timestamp * 1000).toLocaleString()

export function HistoryView({ close }: { close: () => void }) {
  const [query, setQuery] = useState("")
  const [offset, setOffset] = useState(0)
  const [rows, setRows] = useState<HistorySummary[]>()
  const [selected, setSelected] = useState<number>()
  const [detail, setDetail] = useState<HistoryDetail>()
  const [title, setTitle] = useState("")
  const [revision, setRevision] = useState(0)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const [confirm, setConfirm] = useState<"delete" | "clear">()

  useEffect(() => {
    if (selected !== undefined) return
    let active = true
    setRows(undefined)
    setError("")
    void listHistory(query, pageSize, offset).then(
      (value) => { if (active) setRows(value) },
      (cause) => { if (active) setError(historyError(cause)) },
    )
    return () => { active = false }
  }, [query, offset, revision, selected])

  useEffect(() => {
    if (selected === undefined) return
    let active = true
    setDetail(undefined)
    setError("")
    void historyDetail(selected).then(
      (value) => { if (active) { setDetail(value); setTitle(value.conversation.title) } },
      (cause) => { if (active) setError(historyError(cause)) },
    )
    return () => { active = false }
  }, [selected, revision])

  async function act(action: () => Promise<void>, complete?: () => void) {
    if (busy) return
    setBusy(true)
    setError("")
    try {
      await action()
      complete?.()
      setConfirm(undefined)
      setRevision(value => value + 1)
    } catch (cause) { setError(historyError(cause)) }
    finally { setBusy(false) }
  }

  function backToList() {
    setSelected(undefined)
    setDetail(undefined)
    setConfirm(undefined)
  }

  return <section className="flex min-h-0 flex-1 flex-col gap-3" aria-label="Conversation history">
    <header className="flex shrink-0 items-center justify-between gap-2">
      <h1 className="text-lg font-semibold">History</h1>
      <Button type="button" variant="outline" disabled={busy} onClick={selected === undefined ? close : backToList}>Back</Button>
      {selected !== undefined && <Button type="button" variant="outline" disabled={busy} onClick={close}>Assistant</Button>}
    </header>
    {error && <div role="alert" className="flex flex-wrap items-center gap-2 text-sm"><span>{error}</span><Button variant="outline" disabled={busy} onClick={() => setRevision(value => value + 1)}>Retry</Button></div>}
    {selected === undefined ? <>
      <label className="grid gap-1 text-xs">Search conversations
        <input className={fieldClass} value={query} maxLength={200} disabled={busy} onChange={(event) => {
          if (new TextEncoder().encode(event.target.value).length <= 200) { setQuery(event.target.value); setOffset(0) }
        }} placeholder="Title or message text" />
      </label>
      {!rows && !error && <p role="status" className="text-sm text-muted-foreground">Loading history…</p>}
      {rows?.length === 0 && <p className="text-sm text-muted-foreground">{query ? "No matching conversations." : "No saved conversations. Enable history in Settings to save completed analyses."}</p>}
      <div className="grid min-h-0 flex-1 content-start gap-2 overflow-y-auto">
        {rows?.map(row => <button key={row.id} type="button" disabled={busy} onClick={() => { setSelected(row.id); setConfirm(undefined) }}
          className="grid gap-1 rounded-md border border-border bg-card p-3 text-left hover:bg-muted focus-visible:outline-2 focus-visible:outline-primary">
          <strong className="wrap-anywhere text-sm">{row.title}</strong>
          <span className="text-xs text-muted-foreground">{modeLabels[row.mode]} · {date(row.updatedAt)}{row.hasImage ? " · Screenshot" : ""}</span>
        </button>)}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button type="button" variant="outline" disabled={busy || offset === 0} onClick={() => setOffset(value => Math.max(0, value - pageSize))}>Previous</Button>
        <Button type="button" variant="outline" disabled={busy || !rows || rows.length < pageSize || offset >= 100_000} onClick={() => setOffset(value => Math.min(100_000, value + pageSize))}>Next</Button>
        <Button type="button" variant="outline" disabled={busy} onClick={() => setConfirm("clear")}>Clear all history</Button>
      </div>
      {confirm === "clear" && <div className="grid gap-2 rounded-md border border-border p-2 text-sm">
        <p>Delete all stored conversations, messages and screenshots?</p>
        <div className="flex gap-2"><Button disabled={busy} onClick={() => void act(clearHistory, () => setOffset(0))}>Confirm clear</Button><Button variant="outline" disabled={busy} onClick={() => setConfirm(undefined)}>Cancel</Button></div>
      </div>}
    </> : !detail ? !error && <p role="status" className="text-sm text-muted-foreground">Loading conversation…</p> : <>
      <div className="grid min-h-0 flex-1 content-start gap-3 overflow-y-auto">
        <form className="grid gap-2" onSubmit={(event) => { event.preventDefault(); void act(() => renameHistory(selected, title)) }}>
          <label className="grid gap-1 text-xs">Conversation title
            <input className={fieldClass} maxLength={120} value={title} disabled={busy} onChange={(event) => setTitle(event.target.value)} />
          </label>
          <Button type="submit" variant="outline" disabled={busy || !title.trim() || title === detail.conversation.title}>Rename</Button>
        </form>
        <p className="text-xs text-muted-foreground">{modeLabels[detail.conversation.mode]} · {date(detail.conversation.createdAt)} · {detail.conversation.width} × {detail.conversation.height} px</p>
        {detail.conversation.hasImage && <SavedImage id={selected} />}
        {detail.messages.map(message => <article key={message.id} className="grid min-w-0 gap-2 rounded-md border border-border bg-card p-2">
          <p className="text-xs text-muted-foreground">{message.role === "user" ? "You" : "Gemini"} · {date(message.createdAt)}{message.model && ` · ${message.model}`}</p>
          {message.role === "user" ? <p className="whitespace-pre-wrap wrap-anywhere text-sm">{message.text}</p> : <>
            <ResponseMarkdown text={message.text} /><CopyText text={message.text} />
          </>}
        </article>)}
      </div>
      <p className="text-xs text-muted-foreground">{detail.canRestore
        ? "Restore the saved screenshot and conversation to the assistant. Each follow-up requires explicit Send."
        : !detail.conversation.hasImage ? "No saved screenshot. Capture a new region for image-based follow-up."
          : "This conversation reached its context limit. Capture a new region to continue."}</p>
      <div className="flex flex-wrap gap-2">
        <Button type="button" disabled={busy || !detail.canRestore} onClick={() => void act(() => restoreHistory(selected), close)}>Restore conversation</Button>
        <Button type="button" variant="outline" disabled={busy} onClick={() => setConfirm("delete")}>Delete conversation</Button>
      </div>
      {confirm === "delete" && <div className="grid gap-2 rounded-md border border-border p-2 text-sm">
        <p>Delete this conversation and its saved screenshot?</p>
        <div className="flex gap-2"><Button disabled={busy} onClick={() => void act(() => deleteHistory(selected), backToList)}>Confirm delete</Button><Button variant="outline" disabled={busy} onClick={() => setConfirm(undefined)}>Cancel</Button></div>
      </div>}
    </>}
  </section>
}

function SavedImage({ id }: { id: number }) {
  const [url, setUrl] = useState<string>()
  const [error, setError] = useState("")
  useEffect(() => {
    let active = true
    let objectUrl: string | undefined
    void historyImage(id).then(png => {
      if (!active) return
      objectUrl = URL.createObjectURL(new Blob([png], { type: "image/png" }))
      setUrl(objectUrl)
    }).catch(cause => { if (active) setError(historyError(cause)) })
    return () => { active = false; if (objectUrl) URL.revokeObjectURL(objectUrl) }
  }, [id])
  if (error) return <p role="alert" className="text-xs">{error}</p>
  return url ? <img className="max-h-52 max-w-full justify-self-center rounded border border-border object-contain" src={url} alt="Saved screenshot" onError={() => setError("The saved screenshot could not be displayed.")} />
    : <p role="status" className="text-xs text-muted-foreground">Loading saved screenshot…</p>
}
