import { cleanup, render, screen } from "@testing-library/react"
import { afterEach, expect, test, vi } from "vitest"
import { AnalysisPanel } from "@/analysis-panel"

afterEach(cleanup)

test("renders readable Markdown without raw HTML, embedded media, or active links", () => {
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
    result: { phase: "done", text }, running: false, cancelling: false, cancelError: "",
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
})
