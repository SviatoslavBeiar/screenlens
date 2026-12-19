import { useEffect, useRef, useState, type PointerEvent } from "react"
import { Aperture } from "lucide-react"
import { cancelSelection, captureErrorMessage, readSelection, submitSelection, type DragEndpoints, type Point } from "@/capture-ipc"
import { useCaptureState } from "@/use-capture-state"

export function Overlay() {
  const { state: selection, failed } = useCaptureState(readSelection)
  const sessionId = selection?.sessionId
  const pointer = useRef<{ id: number; start: Point } | null>(null)
  const [drag, setDrag] = useState<DragEndpoints>()
  const [message, setMessage] = useState<string>()
  const [sending, setSending] = useState(false)

  useEffect(() => {
    pointer.current = null
    setDrag(undefined)
    setMessage(undefined)
    setSending(false)
    if (sessionId === undefined) return
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault()
        void cancelSelection(sessionId).catch((error: unknown) => setMessage(captureErrorMessage(error)))
      }
    }
    window.addEventListener("keydown", handleKey)
    return () => window.removeEventListener("keydown", handleKey)
  }, [sessionId])

  function point(event: PointerEvent): Point {
    if (!selection) return { x: 0, y: 0 }
    return {
      x: Math.max(0, Math.min(event.clientX, selection.width / selection.scale)),
      y: Math.max(0, Math.min(event.clientY, selection.height / selection.scale)),
    }
  }

  function start(event: PointerEvent<HTMLElement>) {
    if (!selection || sending || pointer.current || event.button !== 0) return
    const startPoint = point(event)
    pointer.current = { id: event.pointerId, start: startPoint }
    event.currentTarget.setPointerCapture(event.pointerId)
    setMessage(undefined)
    setDrag({ start: startPoint, end: startPoint })
  }

  function move(event: PointerEvent<HTMLElement>) {
    if (pointer.current?.id !== event.pointerId) return
    setDrag({ start: pointer.current.start, end: point(event) })
  }

  function end(event: PointerEvent<HTMLElement>) {
    if (sessionId === undefined || pointer.current?.id !== event.pointerId) return
    const endpoints = { start: pointer.current.start, end: point(event) }
    pointer.current = null
    setDrag(undefined)
    setSending(true)
    void submitSelection(sessionId, endpoints).catch((error: unknown) => {
      setMessage(captureErrorMessage(error))
      setSending(false)
    })
  }

  function release(event: PointerEvent<HTMLElement>) {
    if (pointer.current?.id === event.pointerId) {
      pointer.current = null
      setDrag(undefined)
    }
  }

  const rect = selection && drag && {
    left: Math.min(drag.start.x, drag.end.x), top: Math.min(drag.start.y, drag.end.y),
    width: Math.abs(drag.start.x - drag.end.x), height: Math.abs(drag.start.y - drag.end.y),
  }
  const dimensions = rect && selection &&
    `${Math.ceil((rect.left + rect.width) * selection.scale) - Math.floor(rect.left * selection.scale)} × ${Math.ceil((rect.top + rect.height) * selection.scale) - Math.floor(rect.top * selection.scale)} px`

  return (
    <main className="fixed inset-0 touch-none cursor-crosshair overflow-hidden select-none"
      onPointerDown={start} onPointerMove={move} onPointerUp={end} onPointerCancel={release} onLostPointerCapture={release}>
      {rect ? (
        <div className="pointer-events-none absolute capture-selection" style={rect} aria-hidden="true">
          <span className="capture-corner capture-corner-tl" />
          <span className="capture-corner capture-corner-tr" />
          <span className="capture-corner capture-corner-bl" />
          <span className="capture-corner capture-corner-br" />
        </div>
      ) : <div className="pointer-events-none absolute inset-0 capture-scrim" aria-hidden="true" />}
      <div className="pointer-events-none capture-hud">
        <span className="capture-brand"><Aperture aria-hidden="true" size={17} /> ScreenLens</span>
        <span role="status" className={dimensions && !message && !failed ? "capture-dimensions" : "capture-message"}>
          {message || (failed ? "Selection unavailable. Press Alt+F4 to close." : dimensions || "Drag to select · Esc to cancel")}
        </span>
        {dimensions && !message && !failed && <span className="capture-hint">Release to capture · Esc to cancel</span>}
      </div>
    </main>
  )
}
