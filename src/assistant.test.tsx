import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, beforeEach, expect, test, vi } from "vitest"
import { Assistant } from "@/assistant"
import { readPrivacyStatus, readShortcutStatus, retryShortcut, setPrivacyMode, signalAssistantReady } from "@/assistant-ipc"
import { onOpenGeminiSettings, onDismissGeminiSettings } from "@/gemini-ipc"

vi.mock("@/assistant-ipc")
vi.mock("@/gemini-ipc", () => ({
  onOpenGeminiSettings: vi.fn(),
  onDismissGeminiSettings: vi.fn(),
  readGeminiSettings: async () => ({ preferences: { modelId: "", targetLanguage: "en" }, credentialStatus: "missing", settingsError: null }),
}))
vi.mock("@/capture-ipc", () => ({
  readCapture: async () => ({ preview: null, error: null }),
  onCaptureChanged: async () => () => {},
  captureAgain: async () => {},
}))
beforeEach(() => {
  vi.mocked(readPrivacyStatus).mockResolvedValue({ state: "off", requested: false })
  vi.mocked(onOpenGeminiSettings).mockResolvedValue(() => {})
  vi.mocked(onDismissGeminiSettings).mockResolvedValue(() => {})
  vi.mocked(signalAssistantReady).mockResolvedValue()
})
afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

const shortcut = "Ctrl+Alt+Shift+S"

test("assistant reports ready only after rendering and registering the Settings listener", async () => {
  vi.mocked(readShortcutStatus).mockResolvedValue({ shortcut, registered: true })
  let finishRegistration!: (stop: () => void) => void
  vi.mocked(onOpenGeminiSettings).mockReturnValueOnce(new Promise((resolve) => { finishRegistration = resolve }))
  render(<Assistant />)
  expect(screen.getByRole("heading", { name: "ScreenLens" })).toBeTruthy()
  await act(async () => {})
  expect(signalAssistantReady).not.toHaveBeenCalled()
  await act(async () => finishRegistration(() => {}))
  expect(signalAssistantReady).toHaveBeenCalledTimes(1)
})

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

test("Privacy Mode shares the native applied state between toolbar and Settings", async () => {
  vi.mocked(readShortcutStatus).mockResolvedValue({ shortcut, registered: true })
  vi.mocked(setPrivacyMode)
    .mockResolvedValueOnce({ state: "excluded", requested: true })
    .mockResolvedValueOnce({ state: "off", requested: false })
  render(<Assistant />)
  const toggle = screen.getByRole<HTMLButtonElement>("button", { name: "Privacy Mode" })
  await waitFor(() => expect(toggle.disabled).toBe(false))
  expect(toggle.getAttribute("aria-pressed")).toBe("false")
  fireEvent.click(toggle)
  expect(await screen.findByText("Privacy Mode on")).toBeTruthy()
  expect(setPrivacyMode).toHaveBeenLastCalledWith(true)
  expect(toggle.getAttribute("aria-pressed")).toBe("true")
  fireEvent.click(screen.getByRole("button", { name: "Settings" }))
  const setting = screen.getByRole("button", { name: "Privacy Mode" })
  expect(setting.getAttribute("aria-pressed")).toBe("true")
  fireEvent.click(setting)
  expect(await screen.findByText("Privacy Mode off")).toBeTruthy()
  expect(setPrivacyMode).toHaveBeenLastCalledWith(false)
  fireEvent.click(screen.getByRole("button", { name: "Back" }))
  expect(screen.getByRole("button", { name: "Privacy Mode" }).getAttribute("aria-pressed")).toBe("false")
})

test("failed and unconfirmed native protection never show a confirmed enabled state", async () => {
  vi.mocked(readShortcutStatus).mockResolvedValue({ shortcut, registered: true })
  vi.mocked(setPrivacyMode)
    .mockResolvedValueOnce({ state: "off", requested: false, error: "native_failed" })
    .mockResolvedValueOnce({ state: "unknown", requested: true, error: "unconfirmed" })
  render(<Assistant />)
  const toggle = screen.getByRole<HTMLButtonElement>("button", { name: "Privacy Mode" })
  await waitFor(() => expect(toggle.disabled).toBe(false))
  fireEvent.click(toggle)
  expect(await screen.findByText(/could not apply the requested Privacy Mode/)).toBeTruthy()
  expect(toggle.getAttribute("aria-pressed")).toBe("false")
  expect(screen.queryByText("Privacy Mode on")).toBeNull()
  fireEvent.click(toggle)
  expect(await screen.findByText("Privacy status unconfirmed")).toBeTruthy()
  expect(toggle.getAttribute("aria-pressed")).toBe("mixed")
  expect(screen.queryByText("Privacy Mode on")).toBeNull()
  expect(toggle.getAttribute("title")).toBe("Disable Privacy Mode")
})

test("restored and unsupported native state are displayed accurately", async () => {
  vi.mocked(readShortcutStatus).mockResolvedValue({ shortcut, registered: true })
  vi.mocked(readPrivacyStatus)
    .mockResolvedValueOnce({ state: "monitor_only", requested: true })
    .mockResolvedValueOnce({ state: "unsupported", requested: false, error: "unsupported" })
  render(<Assistant />)
  expect(await screen.findByText(/window content may appear blank/)).toBeTruthy()
  expect(screen.getByRole("button", { name: "Privacy Mode" }).getAttribute("aria-pressed")).toBe("true")
  fireEvent.focus(window)
  expect(await screen.findByText("Privacy Mode unavailable")).toBeTruthy()
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "Privacy Mode" }).disabled).toBe(true)
  expect(setPrivacyMode).not.toHaveBeenCalled()
})
