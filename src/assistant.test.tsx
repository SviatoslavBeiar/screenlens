import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, expect, test, vi } from "vitest"
import { Assistant } from "@/assistant"
import { readShortcutStatus, retryShortcut } from "@/assistant-ipc"

vi.mock("@/assistant-ipc")
vi.mock("@/gemini-ipc", () => ({
  onOpenGeminiSettings: async () => () => {},
  onDismissGeminiSettings: async () => () => {},
  readGeminiSettings: async () => ({ preferences: {} }),
}))
vi.mock("@/capture-ipc", () => ({
  readCapture: async () => ({ preview: null, error: null }),
  onCaptureChanged: async () => () => {},
  captureAgain: async () => {},
}))
afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

const shortcut = "Ctrl+Alt+Shift+S"

test("offers a retry after a shortcut conflict and shows recovery", async () => {
  vi.mocked(readShortcutStatus).mockResolvedValue({ shortcut, registered: false })
  vi.mocked(retryShortcut)
    .mockResolvedValueOnce({ shortcut, registered: false })
    .mockResolvedValueOnce({ shortcut, registered: true })

  render(<Assistant />)
  expect(await screen.findByText(/Capture is still available/)).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: "Retry shortcut" }))
  expect(await screen.findByText(/Shortcut unavailable/)).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: "Retry shortcut" }))
  expect(await screen.findByText(/Ready\. This shortcut/)).toBeTruthy()
  expect(retryShortcut).toHaveBeenCalledTimes(2)
  expect(screen.queryByRole("button", { name: "Retry shortcut" })).toBeNull()
})

test("shows an actionable error if the status command fails", async () => {
  vi.mocked(readShortcutStatus).mockRejectedValue(new Error("IPC failed"))
  render(<Assistant />)
  expect((await screen.findByRole("alert")).textContent).toMatch(/could not be loaded/)
  expect(screen.getByRole("button", { name: "Retry shortcut" })).toBeTruthy()
})
