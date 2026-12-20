import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, expect, test, vi } from "vitest"
import { GeminiSettings } from "@/gemini-settings"
import { readGeminiSettings, startAnalysis } from "@/gemini-ipc"
import { readShortcutStatus, setCaptureShortcut } from "@/assistant-ipc"

vi.mock("@/gemini-ipc")
vi.mock("@/assistant-ipc")
afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

test("sends only after the explicit image action and ignores stale deltas", async () => {
  vi.mocked(readShortcutStatus).mockResolvedValue({ shortcut: "Ctrl+Alt+Shift+S", registered: true })
  vi.mocked(readGeminiSettings).mockResolvedValue({
    preferences: { modelId: "model-test", targetLanguage: "en" },
    settingsError: null,
    credentialStatus: "configured",
    sessionId: 7,
    nextRequestId: 9,
  })
  vi.mocked(startAnalysis).mockImplementation(async (ticket, _image, _mode, _language, receive) => {
    receive({ ...ticket, sessionId: 6, kind: "delta", text: "stale text" })
    receive({ ...ticket, kind: "delta", text: "A synthetic answer" })
    receive({ ...ticket, kind: "done" })
  })

  const { container } = render(<GeminiSettings close={() => {}} />)
  await screen.findByText("API key stored")
  expect(startAnalysis).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole("button", { name: "Send synthetic image to Gemini" }))
  expect(await screen.findByText("Response complete.")).toBeTruthy()
  expect(startAnalysis).toHaveBeenCalledWith({ sessionId: 7, requestId: 9 }, { kind: "synthetic" }, "explain", undefined, expect.any(Function))
  expect(screen.getByLabelText("Gemini response").textContent).toContain("A synthetic answer")
  expect(container.querySelector("script")).toBeNull()
})

test("offers shortcut selection, preserves the previous shortcut on conflict and resets", async () => {
  vi.mocked(readGeminiSettings).mockResolvedValue({ preferences: { modelId: "", targetLanguage: "en" }, settingsError: null, credentialStatus: "missing", sessionId: 1, nextRequestId: 1 })
  vi.mocked(readShortcutStatus).mockResolvedValue({ shortcut: "Ctrl+Alt+Shift+S", registered: true })
  vi.mocked(setCaptureShortcut).mockResolvedValueOnce({ shortcut: "Ctrl+Alt+Shift+S", registered: true, error: "shortcut_conflict" })
    .mockResolvedValueOnce({ shortcut: "Ctrl+Alt+Shift+S", registered: true })
  render(<GeminiSettings close={() => {}} />)
  await screen.findAllByText("Ctrl+Alt+Shift+S · Registered")
  fireEvent.change(screen.getByLabelText("Modifiers"), { target: { value: "Ctrl+Shift" } })
  fireEvent.change(screen.getByLabelText("Key"), { target: { value: "K" } })
  fireEvent.click(screen.getByRole("button", { name: "Apply shortcut" }))
  expect(await screen.findByText(/previous working shortcut/)).toBeTruthy()
  expect(setCaptureShortcut).toHaveBeenCalledWith("Ctrl+Shift+K", "capture")
  fireEvent.click(screen.getByRole("button", { name: "Reset to default" }))
  expect(setCaptureShortcut).toHaveBeenLastCalledWith("Ctrl+Alt+Shift+S", "capture")
})

test("translation shortcut recovers from conflict and resets independently", async () => {
  vi.mocked(readGeminiSettings).mockResolvedValue({ preferences: { modelId: "", targetLanguage: "uk" }, settingsError: null, credentialStatus: "missing", sessionId: 1, nextRequestId: 1 })
  vi.mocked(readShortcutStatus).mockImplementation(async translation => ({ shortcut: translation === "translation" ? "Ctrl+Alt+U" : translation === "smart" ? "Ctrl+Alt+Shift+A" : "Ctrl+Alt+Shift+S", registered: true }))
  vi.mocked(setCaptureShortcut).mockResolvedValueOnce({ shortcut: "Ctrl+Alt+U", registered: true, error: "shortcut_conflict" })
    .mockResolvedValueOnce({ shortcut: "Ctrl+Alt+Shift+T", registered: true })
  render(<GeminiSettings close={() => {}} />)
  await screen.findByText("Ctrl+Alt+U · Registered")
  fireEvent.change(screen.getByLabelText("Translation key"), { target: { value: "K" } })
  fireEvent.click(screen.getByText("Apply translation shortcut"))
  expect(await screen.findByText(/previous working shortcut/)).toBeTruthy()
  expect(setCaptureShortcut).toHaveBeenCalledWith("Ctrl+Alt+K", "translation")
  fireEvent.click(screen.getByText("Reset translation shortcut"))
  expect(await screen.findByText("Ctrl+Alt+Shift+T · Registered")).toBeTruthy()
  expect(setCaptureShortcut).toHaveBeenLastCalledWith("Ctrl+Alt+Shift+T", "translation")
  expect(screen.getByText("Ctrl+Alt+Shift+S · Registered")).toBeTruthy()
})

test("smart shortcut recovers from conflict and resets independently", async () => {
  vi.mocked(readGeminiSettings).mockResolvedValue({ preferences: { modelId: "", targetLanguage: "uk" }, settingsError: null, credentialStatus: "missing", sessionId: 1, nextRequestId: 1 })
  vi.mocked(readShortcutStatus).mockImplementation(async translation => ({ shortcut: translation === "smart" ? "Ctrl+Alt+U" : translation === "translation" ? "Ctrl+Alt+Shift+T" : "Ctrl+Alt+Shift+S", registered: true }))
  vi.mocked(setCaptureShortcut).mockResolvedValueOnce({ shortcut: "Ctrl+Alt+U", registered: true, error: "shortcut_conflict" })
    .mockResolvedValueOnce({ shortcut: "Ctrl+Alt+Shift+A", registered: true })
  render(<GeminiSettings close={() => {}} />)
  await screen.findByText("Ctrl+Alt+U · Registered")
  fireEvent.change(screen.getByLabelText("Smart key"), { target: { value: "K" } })
  fireEvent.click(screen.getByText("Apply smart shortcut"))
  expect(await screen.findByText(/previous working shortcut/)).toBeTruthy()
  expect(setCaptureShortcut).toHaveBeenCalledWith("Ctrl+Alt+K", "smart")
  fireEvent.click(screen.getByText("Reset smart shortcut"))
  expect(await screen.findByText("Ctrl+Alt+Shift+A · Registered")).toBeTruthy()
  expect(setCaptureShortcut).toHaveBeenLastCalledWith("Ctrl+Alt+Shift+A", "smart")
  expect(screen.getByText("Ctrl+Alt+Shift+S · Registered")).toBeTruthy()
})
