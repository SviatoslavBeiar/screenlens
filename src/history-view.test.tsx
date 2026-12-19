import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, beforeEach, expect, test, vi } from "vitest"
import { HistoryView } from "@/history-view"
import { HistorySettings } from "@/history-settings"
import { startAnalysis } from "@/gemini-ipc"
import { clearHistory, deleteHistory, historyDetail, historyImage, listHistory, renameHistory, restoreHistory, saveHistoryPreferences, type HistoryDetail } from "@/history-ipc"

vi.mock("@/gemini-ipc")
vi.mock("@/history-ipc", async original => ({
  ...await original<typeof import("@/history-ipc")>(),
  listHistory: vi.fn(), historyDetail: vi.fn(), historyImage: vi.fn(),
  renameHistory: vi.fn(), deleteHistory: vi.fn(), clearHistory: vi.fn(), restoreHistory: vi.fn(), saveHistoryPreferences: vi.fn(),
}))

const row = { id: 8, title: "Synthetic conversation", createdAt: 100, updatedAt: 120, mode: "ask" as const, width: 60, height: 45, hasImage: false }
const detail: HistoryDetail = { conversation: row, canRestore: false, messages: [
  { id: 1, role: "user", text: "What is shown?", createdAt: 100, model: null },
  { id: 2, role: "assistant", text: "**Synthetic answer**", createdAt: 101, model: "fixture-model" },
] }

beforeEach(() => {
  vi.mocked(listHistory).mockResolvedValue([row])
  vi.mocked(historyDetail).mockResolvedValue(detail)
  vi.mocked(renameHistory).mockResolvedValue()
  vi.mocked(deleteHistory).mockResolvedValue()
  vi.mocked(clearHistory).mockResolvedValue()
  vi.mocked(restoreHistory).mockResolvedValue()
  vi.mocked(saveHistoryPreferences).mockResolvedValue()
})
afterEach(() => { cleanup(); vi.unstubAllGlobals(); vi.resetAllMocks() })

test("history loading and search are offline; missing screenshot stays readable", async () => {
  vi.mocked(listHistory).mockRejectedValueOnce("unavailable")
  render(<HistoryView close={() => {}} />)
  expect(screen.getByText("Loading history…")).toBeTruthy()
  expect(await screen.findByText(/Local history is unavailable/)).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: "Retry" }))
  await screen.findByText(row.title)
  fireEvent.change(screen.getByLabelText("Search conversations"), { target: { value: "answer" } })
  await waitFor(() => expect(listHistory).toHaveBeenLastCalledWith("answer", 20, 0))
  fireEvent.click(await screen.findByText(row.title))
  expect(await screen.findByText("Synthetic answer")).toBeTruthy()
  expect(screen.getByText(/No saved screenshot/)).toBeTruthy()
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Restore conversation" }).disabled).toBe(true)
  expect(startAnalysis).not.toHaveBeenCalled()
  expect(historyImage).not.toHaveBeenCalled()
  fireEvent.change(screen.getByLabelText("Conversation title"), { target: { value: "Updated" } })
  fireEvent.click(screen.getByRole("button", { name: "Rename" }))
  await waitFor(() => expect(renameHistory).toHaveBeenCalledWith(8, "Updated"))
  await screen.findByText("Synthetic answer")
  fireEvent.click(screen.getByRole("button", { name: "Delete conversation" }))
  expect(deleteHistory).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole("button", { name: "Confirm delete" }))
  await waitFor(() => expect(deleteHistory).toHaveBeenCalledWith(8))
})

test("restoring saved image needs an explicit action and revokes detail preview URL", async () => {
  const revoke = vi.fn()
  vi.stubGlobal("URL", class extends URL {
    static createObjectURL = vi.fn(() => "blob:stored")
    static revokeObjectURL = revoke
  })
  vi.mocked(historyDetail).mockResolvedValue({ ...detail, canRestore: true, conversation: { ...row, hasImage: true } })
  vi.mocked(historyImage).mockResolvedValue(new Uint8Array([0x89, 0x50]).buffer)
  const close = vi.fn()
  const { unmount } = render(<HistoryView close={close} />)
  fireEvent.click(await screen.findByText(row.title))
  expect((await screen.findByAltText("Saved screenshot")).getAttribute("src")).toBe("blob:stored")
  expect(restoreHistory).not.toHaveBeenCalled()
  expect(startAnalysis).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole("button", { name: "Restore conversation" }))
  await waitFor(() => expect(close).toHaveBeenCalled())
  expect(restoreHistory).toHaveBeenCalledWith(8)
  expect(startAnalysis).not.toHaveBeenCalled()
  unmount()
  expect(revoke).toHaveBeenCalledWith("blob:stored")
})

test("history settings default off and clearing requires confirmation", async () => {
  const refresh = vi.fn(async () => {})
  render(<HistorySettings disabled={false} refresh={refresh} />)
  const history = screen.getByRole<HTMLInputElement>("checkbox", { name: "Save conversation history" })
  const screenshots = screen.getByRole<HTMLInputElement>("checkbox", { name: "Save screenshots" })
  expect(history.checked).toBe(false)
  expect(screenshots.disabled).toBe(true)
  fireEvent.click(history)
  fireEvent.click(screenshots)
  fireEvent.click(screen.getByRole("button", { name: "Save history preferences" }))
  await waitFor(() => expect(saveHistoryPreferences).toHaveBeenCalledWith({ enabled: true, saveScreenshots: true, retentionDays: 30 }))
  await screen.findByText("History preferences saved.")
  fireEvent.click(screen.getByRole("button", { name: "Clear all history" }))
  expect(clearHistory).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole("button", { name: "Confirm clear" }))
  expect(await screen.findByText("History cleared.")).toBeTruthy()
  expect(clearHistory).toHaveBeenCalledTimes(1)
})
