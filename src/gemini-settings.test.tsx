import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, expect, test, vi } from "vitest"
import { GeminiSettings } from "@/gemini-settings"
import { readGeminiSettings, startAnalysis } from "@/gemini-ipc"

vi.mock("@/gemini-ipc")
afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

test("sends only after the explicit image action and ignores stale deltas", async () => {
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
