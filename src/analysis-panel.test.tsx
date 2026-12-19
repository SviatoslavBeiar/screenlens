import { cleanup, fireEvent, render, screen } from "@testing-library/react"
import { writeText } from "@tauri-apps/plugin-clipboard-manager"
import { afterEach, expect, test, vi } from "vitest"
import { AnalysisPanel } from "@/analysis-panel"

afterEach(cleanup)
vi.mock("@tauri-apps/plugin-clipboard-manager")

test("renders readable Markdown safely and copies individual code blocks", async () => {
  vi.mocked(writeText).mockResolvedValue()
  const text = [
    "## Explanation",
    "",
    "A paragraph with **bold** and `inline()`.",
    "",
    "- A list item",
    "",
    "```js",
    "example()",
    "```",
    "",
    "[External](https://example.invalid/) [Script](javascript:alert%281%29)",
    "",
    "![Remote image](https://example.invalid/image.png)",
    "",
    "<script>rawHtmlMarker()</script>",
    "",
    "<video src='https://example.invalid/video.mp4'>rawVideoMarker</video>",
  ].join("\n")
  render(<AnalysisPanel defaultLanguage="en" disabled={false} analysis={{
    result: { phase: "done", text }, history: [], running: false, cancelling: false, cancelError: "",
    send: vi.fn(), cancel: vi.fn(),
  }} />)
  const response = screen.getByLabelText("Gemini response")
  expect(screen.getByRole("heading", { name: "Explanation" })).toBeTruthy()
  expect(response.querySelector("p strong")?.textContent).toBe("bold")
  expect(response.querySelector("p code")?.textContent).toBe("inline()")
  expect(screen.getByRole("listitem").textContent).toBe("A list item")
  expect(response.querySelector("pre code")?.textContent).toBe("example()\n")
  expect(response.textContent).toContain("External Script")
  expect(response.querySelector("a, img, iframe, video, script, [src], [href]")).toBeNull()
  expect(response.textContent).not.toContain("rawHtmlMarker")
  fireEvent.click(screen.getByRole("button", { name: "Copy code" }))
  expect(await screen.findByText("Code copied.")).toBeTruthy()
  expect(writeText).toHaveBeenCalledWith("example()\n")
})
