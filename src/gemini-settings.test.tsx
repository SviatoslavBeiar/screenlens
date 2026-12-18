import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { afterEach, expect, test, vi } from "vitest"
import { GeminiSettings } from "@/gemini-settings"
import { readGeminiSettings, sendSyntheticImage } from "@/gemini-ipc"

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
  vi.mocked(sendSyntheticImage).mockImplementation(async (ticket, _mode, receive) => {
    receive({ ...ticket, sessionId: 6, kind: "delta", text: "stale text" })
    receive({ ...ticket, kind: "delta", text: "<script>untrusted text</script>" })
    receive({ ...ticket, kind: "done" })
  })

  const { container } = render(<GeminiSettings close={() => {}} />)
  await screen.findByText("API key stored")
  expect(sendSyntheticImage).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole("button", { name: "Send synthetic image to Gemini" }))
  expect(await screen.findByText("Response complete.")).toBeTruthy()
  expect(sendSyntheticImage).toHaveBeenCalledWith({ sessionId: 7, requestId: 9 }, "explain", expect.any(Function))
  expect(screen.getByLabelText("Gemini response").textContent).toBe("<script>untrusted text</script>")
  expect(container.querySelector("script")).toBeNull()
})
