import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, beforeEach, expect, test, vi } from "vitest"
import { cancelSelection, onCaptureChanged, readSelection, submitSelection } from "@/capture-ipc"
import { Overlay } from "@/overlay"

vi.mock("@/capture-ipc")

beforeEach(() => {
  vi.mocked(onCaptureChanged).mockResolvedValue(() => {})
  vi.mocked(readSelection).mockResolvedValue({ sessionId: 7, width: 900, height: 600, scale: 1.5 })
  vi.mocked(submitSelection).mockResolvedValue()
  vi.mocked(cancelSelection).mockResolvedValue()
})

afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

test("decorated overlay displays physical dimensions and submits the original drag endpoints", async () => {
  const { container } = render(<Overlay />)
  const main = screen.getByRole("main")
  main.setPointerCapture = vi.fn()
  await waitFor(() => expect(readSelection).toHaveBeenCalled())

  fireEvent.pointerDown(main, { pointerId: 1, button: 0, clientX: 120, clientY: 100 })
  fireEvent.pointerMove(main, { pointerId: 1, clientX: 40, clientY: 20 })

  expect(screen.getByRole("status").textContent).toBe("120 × 120 px")
  const outline = container.querySelector<HTMLElement>(".capture-selection")
  expect(outline?.style.left).toBe("40px")
  expect(outline?.style.top).toBe("20px")
  expect(outline?.style.width).toBe("80px")
  expect(outline?.querySelectorAll(".capture-corner")).toHaveLength(4)
  expect(submitSelection).not.toHaveBeenCalled()

  fireEvent.pointerUp(main, { pointerId: 1, clientX: 40, clientY: 20 })
  expect(submitSelection).toHaveBeenCalledWith(7, { start: { x: 120, y: 100 }, end: { x: 40, y: 20 } })
})

test("Escape still cancels the active selection", async () => {
  render(<Overlay />)
  await waitFor(() => {
    fireEvent.keyDown(window, { key: "Escape" })
    expect(cancelSelection).toHaveBeenCalledWith(7)
  })
  expect(submitSelection).not.toHaveBeenCalled()
})
