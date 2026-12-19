import { writeText } from "@tauri-apps/plugin-clipboard-manager"
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, beforeEach, expect, test, vi } from "vitest"
import { CapturePreview } from "@/capture-preview"
import { discardCapture, onCaptureChanged, readCapture, readPreview } from "@/capture-ipc"
import { cancelAnalysis, readGeminiSettings, startAnalysis, type AnalysisEvent, type Ticket } from "@/gemini-ipc"
import { saveAnalysisChoices } from "@/assistant-ipc"

vi.mock("@tauri-apps/plugin-clipboard-manager")
vi.mock("@/assistant-ipc")
vi.mock("@/capture-ipc", async (original) => ({
  ...await original<typeof import("@/capture-ipc")>(),
  captureAgain: vi.fn(),
  discardCapture: vi.fn(),
  onCaptureChanged: vi.fn(),
  readCapture: vi.fn(),
  readPreview: vi.fn(),
}))
vi.mock("@/gemini-ipc", async (original) => ({
  ...await original<typeof import("@/gemini-ipc")>(),
  cancelAnalysis: vi.fn(),
  readGeminiSettings: vi.fn(),
  startAnalysis: vi.fn(),
}))

const view = {
  preferences: { modelId: "model-test", targetLanguage: "en" },
  settingsError: null,
  credentialStatus: "configured" as const,
  sessionId: 7,
  nextRequestId: 9,
}
const preview = { sessionId: 4, width: 60, height: 45 }
const ticket = { sessionId: 7, requestId: 9 }
const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47]).buffer
const createObjectURL = vi.fn()
const revokeObjectURL = vi.fn()
let refreshCapture: () => void

beforeEach(() => {
  vi.stubGlobal("URL", class extends URL {
    static createObjectURL = createObjectURL
    static revokeObjectURL = revokeObjectURL
  })
  createObjectURL.mockReturnValue("blob:crop")
  vi.mocked(onCaptureChanged).mockImplementation(async (refresh) => {
    refreshCapture = refresh
    return () => {}
  })
  vi.mocked(readCapture).mockResolvedValue({ preview, error: null })
  vi.mocked(readPreview).mockResolvedValue(png)
  vi.mocked(readGeminiSettings).mockResolvedValue(view)
  vi.mocked(cancelAnalysis).mockResolvedValue()
  vi.mocked(writeText).mockResolvedValue()
  vi.mocked(saveAnalysisChoices).mockResolvedValue()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  vi.resetAllMocks()
})

async function openCapture() {
  render(<CapturePreview onRunningChange={vi.fn()} />)
  const image = await screen.findByAltText("Selected screen region")
  const send = screen.getByRole<HTMLButtonElement>("button", { name: "Send to Gemini" })
  expect(send.disabled).toBe(true)
  fireEvent.load(image)
  return send
}

function installStream() {
  const streams: Array<{ active: Ticket; receive: (event: AnalysisEvent) => void }> = []
  vi.mocked(startAnalysis).mockImplementation(async (active, _image, _mode, _language, receive) => {
    streams.push({ active, receive })
  })
  return streams
}

test("restored conversation stays offline until explicit follow-up", async () => {
  vi.mocked(readCapture).mockResolvedValue({ preview, error: null, restored: [{ question: "Stored question", answer: "Stored answer" }] })
  installStream()
  await openCapture()
  expect(screen.getByText("Stored answer")).toBeTruthy()
  expect(screen.getByText("Saved screenshot")).toBeTruthy()
  expect(startAnalysis).not.toHaveBeenCalled()
  fireEvent.change(screen.getByLabelText(/Follow-up question/), { target: { value: "Continue the explanation" } })
  fireEvent.click(screen.getByRole("button", { name: "Send follow-up to Gemini" }))
  await waitFor(() => expect(startAnalysis).toHaveBeenCalledWith(ticket, { kind: "capture", captureSessionId: 4 }, "ask", undefined, expect.any(Function), { question: "Continue the explanation", followUp: true }))
})

test("reviews the matching crop and sends the selected language only after consent", async () => {
  const streams = installStream()
  const send = await openCapture()
  expect(readPreview).toHaveBeenCalledWith(preview.sessionId)
  expect(createObjectURL.mock.calls[0][0]).toBeInstanceOf(Blob)
  expect(screen.getByText("60 × 45 px")).toBeTruthy()
  expect(screen.getByText("model-test")).toBeTruthy()
  expect(screen.getByRole("button", { name: "Explain" }).getAttribute("aria-pressed")).toBe("true")
  fireEvent.click(screen.getByRole("button", { name: "Translate" }))
  expect(screen.getByRole("button", { name: "Translate" }).getAttribute("aria-pressed")).toBe("true")
  fireEvent.change(screen.getByLabelText(/Target language/), { target: { value: "pl" } })
  expect(startAnalysis).not.toHaveBeenCalled()
  act(() => {
    fireEvent.click(send)
    fireEvent.click(send)
  })
  await waitFor(() => expect(startAnalysis).toHaveBeenCalledTimes(1))
  expect(startAnalysis).toHaveBeenCalledWith(ticket, { kind: "capture", captureSessionId: 4 }, "translate", "pl", expect.any(Function))
  expect(await screen.findByText("Starting request…")).toBeTruthy()
  act(() => streams[0].receive({ ...ticket, requestId: 8, kind: "delta", text: "obsolete" }))
  expect(screen.queryByText("obsolete")).toBeNull()
  act(() => streams[0].receive({ ...ticket, kind: "delta", text: "**First**" }))
  expect(screen.getByText("Receiving response…")).toBeTruthy()
  expect(screen.getByText("First").tagName).toBe("STRONG")
  act(() => {
    streams[0].receive({ ...ticket, kind: "delta", text: " answer." })
    streams[0].receive({ ...ticket, kind: "done" })
  })
  expect(screen.getByText("Response complete.")).toBeTruthy()
  fireEvent.click(screen.getByRole("button", { name: "Copy response" }))
  expect(await screen.findByText("Response copied.")).toBeTruthy()
  expect(writeText).toHaveBeenCalledWith("**First** answer.")
  fireEvent.keyDown(screen.getByLabelText("Conversation"), { key: "Enter" })
  expect(startAnalysis).toHaveBeenCalledTimes(1)
})

test("keeps interrupted and cancelled text incomplete and allows a fresh request", async () => {
  const streams = installStream()
  const send = await openCapture()
  fireEvent.keyDown(document.body, { key: "Enter" })
  await waitFor(() => expect(streams).toHaveLength(1))
  act(() => {
    streams[0].receive({ ...ticket, kind: "delta", text: "First partial" })
    streams[0].receive({ ...ticket, kind: "error", code: "interrupted_stream" })
  })
  expect(screen.getByRole("alert").textContent).toContain("ended early")
  expect(screen.getByText(/Partial response is incomplete/)).toBeTruthy()
  expect(screen.getByText("First partial")).toBeTruthy()

  vi.mocked(readGeminiSettings).mockResolvedValue({ ...view, nextRequestId: 10 })
  fireEvent.click(screen.getByRole("button", { name: "Fix Code" }))
  fireEvent.click(send)
  await waitFor(() => expect(streams).toHaveLength(2))
  const { active, receive } = streams[1]
  expect(startAnalysis).toHaveBeenLastCalledWith(active, { kind: "capture", captureSessionId: 4 }, "fix_code", undefined, expect.any(Function))
  act(() => {
    streams[0].receive({ ...ticket, kind: "delta", text: "late text" })
    receive({ ...active, kind: "delta", text: "Second partial" })
  })
  expect(screen.queryByText("First partial")).toBeNull()
  expect(screen.queryByText("late text")).toBeNull()
  expect(screen.getByRole("button", { name: "Cancel response" })).toBeTruthy()
  fireEvent.keyDown(document.body, { key: "Escape" })
  expect(cancelAnalysis).toHaveBeenCalledWith(active)
  expect(screen.getByText("Cancelling…")).toBeTruthy()
  act(() => receive({ ...active, kind: "cancelled" }))
  expect(screen.getByText(/Response cancelled.*incomplete/)).toBeTruthy()
  expect(screen.getByText("Second partial")).toBeTruthy()
  expect(send.disabled).toBe(false)
})

test("discard releases the preview and missing credentials keep the crop local", async () => {
  vi.mocked(readGeminiSettings).mockResolvedValue({ ...view, credentialStatus: "missing" })
  vi.mocked(discardCapture).mockImplementation(async () => {
    vi.mocked(readCapture).mockResolvedValue({ preview: null, error: null })
    refreshCapture()
  })
  const send = await openCapture()
  expect(await screen.findByText("Add a Gemini API key in Settings.")).toBeTruthy()
  expect(send.disabled).toBe(true)
  fireEvent.click(screen.getByRole("button", { name: "Discard capture" }))
  await waitFor(() => expect(revokeObjectURL).toHaveBeenCalledWith("blob:crop"))
  expect(discardCapture).toHaveBeenCalledWith(4)
  expect(screen.queryByAltText("Selected screen region")).toBeNull()
  expect(startAnalysis).not.toHaveBeenCalled()
})

test("replacing a view cancels its request, drops its URL and ignores late events", async () => {
  const streams = installStream()
  const send = await openCapture()
  fireEvent.click(send)
  await waitFor(() => expect(streams).toHaveLength(1))
  createObjectURL.mockReturnValue("blob:replacement")
  vi.mocked(readCapture).mockResolvedValue({ preview: { ...preview, sessionId: 5 }, error: null })
  await act(async () => refreshCapture())
  expect(revokeObjectURL).toHaveBeenCalledWith("blob:crop")
  expect(cancelAnalysis).toHaveBeenCalledWith(ticket)
  expect(screen.getByAltText("Selected screen region").getAttribute("src")).toBe("blob:replacement")
  act(() => streams[0].receive({ ...ticket, kind: "delta", text: "Previous capture response" }))
  expect(screen.queryByLabelText("Gemini response")).toBeNull()
})

test("Ask and follow-up require explicit actions, preserve completed turns, and clear on recapture", async () => {
  const streams = installStream()
  const send = await openCapture()
  fireEvent.click(screen.getByRole("button", { name: "Expand preview" }))
  expect(screen.getByRole("button", { name: "Collapse preview" }).getAttribute("aria-expanded")).toBe("true")
  fireEvent.click(screen.getByRole("button", { name: "Collapse preview" }))
  fireEvent.keyDown(document.body, { key: "4" })
  const question = screen.getByLabelText("Question (Ctrl+Enter to send)")
  expect(send.disabled).toBe(true)
  fireEvent.change(question, { target: { value: "Explain the algorithm\nwith an example" } })
  fireEvent.keyDown(question, { key: "1" })
  fireEvent.keyDown(question, { key: "Enter" })
  expect(screen.getByRole("button", { name: "Ask" }).getAttribute("aria-pressed")).toBe("true")
  expect(startAnalysis).not.toHaveBeenCalled()
  fireEvent.keyDown(question, { key: "Enter", ctrlKey: true })
  await waitFor(() => expect(streams).toHaveLength(1))
  expect(startAnalysis).toHaveBeenLastCalledWith(ticket, { kind: "capture", captureSessionId: 4 }, "ask", undefined, expect.any(Function), { question: "Explain the algorithm\nwith an example" })
  act(() => {
    streams[0].receive({ ...ticket, kind: "delta", text: "First answer" })
    streams[0].receive({ ...ticket, kind: "done" })
  })
  const follow = screen.getByLabelText(/Follow-up question/)
  fireEvent.change(follow, { target: { value: "What is its complexity?" } })
  expect(startAnalysis).toHaveBeenCalledTimes(1)
  vi.mocked(readGeminiSettings).mockResolvedValue({ ...view, nextRequestId: 10 })
  fireEvent.click(screen.getByRole("button", { name: "Send follow-up to Gemini" }))
  await waitFor(() => expect(streams).toHaveLength(2))
  expect(startAnalysis).toHaveBeenLastCalledWith(streams[1].active, { kind: "capture", captureSessionId: 4 }, "ask", undefined, expect.any(Function), { question: "What is its complexity?", followUp: true })
  expect(screen.getByText("First answer")).toBeTruthy()
  vi.mocked(readCapture).mockResolvedValue({ preview: { ...preview, sessionId: 5 }, error: null })
  await act(async () => refreshCapture())
  expect(screen.queryByText("First answer")).toBeNull()
  expect(screen.queryByLabelText(/Follow-up question/)).toBeNull()
})
