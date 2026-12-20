import { invoke } from "@tauri-apps/api/core"
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, expect, test, vi } from "vitest"
import { closeCorner, foreground, placement, TranslationOverlay } from "@/translation-overlay"
import { TranslationReview } from "@/translation-review"
import { cancelAnalysis, readGeminiSettings } from "@/gemini-ipc"

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }))
vi.mock("@/gemini-ipc", () => ({ readGeminiSettings: vi.fn(), cancelAnalysis: vi.fn(), geminiError: String }))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  vi.resetAllMocks()
})

const block = { heading: false, lineCount: 1, lineHeight: 20, align: "left" as const, background: [240, 235, 230] as [number, number, number], id: 0, x: 32, y: 16, width: 100, height: 20, text: "Довгий переклад для перевірки перенесення слів" }
const layout = { width: 150, height: 75, blocks: [block, { ...block, id: 1, y: 46, text: "<script>unsafe</script>" }] }

test("physical crop scales into the viewport and stays within the next line and right edge", () => {
  for (const dpi of [1, 1.25, 1.5, 2]) {
    const box = placement(block, layout, 150 / dpi, 75 / dpi)
    expect(box.left).toBeCloseTo(30 / dpi)
    expect(box.top).toBeCloseTo(15 / dpi)
    expect(box.left + box.width).toBeCloseTo(134 / dpi)
    expect(box.top + box.maxHeight).toBeCloseTo(45 / dpi)
  }
})

test("shows text literally, shrinks overflow, signals readiness after render and cleans up Escape", async () => {
  vi.stubGlobal("innerWidth", 150)
  vi.stubGlobal("innerHeight", 75)
  vi.spyOn(HTMLSpanElement.prototype, "getBoundingClientRect").mockReturnValue({ height: 200 } as DOMRect)
  vi.mocked(invoke).mockResolvedValue(layout)
  const { unmount } = render(<TranslationOverlay />)
  const text = await screen.findByText(block.text)
  const line = text.parentElement!
  expect(line.style.backgroundColor).toBe("rgb(240, 235, 230)")
  expect(line.style.color).toBe("rgb(0, 0, 0)")
  expect(line.style.textAlign).toBe("left")
  expect(parseFloat(line.style.fontSize)).toBeCloseTo(21.2 * 0.8)
  expect(line.classList.contains("overflow-auto")).toBe(true)
  expect(line.classList.contains("wrap-anywhere")).toBe(true)
  expect(screen.getByText(layout.blocks[1].text)).toBeTruthy()
  expect(document.querySelector("script")).toBeNull()
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("translation_ready"))
  fireEvent.keyDown(window, { key: "Escape" })
  fireEvent.click(screen.getByRole("button", { name: "Close translation" }))
  unmount()
  fireEvent.keyDown(window, { key: "Escape" })
  expect(vi.mocked(invoke).mock.calls.filter(([cmd]) => cmd === "close_translation")).toHaveLength(2)
})

test("paragraphs retain their alignment anchors and derive one font size from the source line height", () => {
  for (const align of ["right", "center"] as const) {
    const paragraph = { ...block, height: 54, align }
    const box = placement(paragraph, { ...layout, blocks: [paragraph] }, 150, 75)
    expect(box.left + box.width).toBe(134)
    expect(box.fontSize).toBeCloseTo(21.2)
  }
  expect(foreground([10, 25, 30])).toBe("#fff")
  expect(foreground([116, 116, 116])).toBe("#fff")
  expect(foreground([118, 118, 118])).toBe("#000")
  expect(foreground([255, 255, 255])).toBe("#000")
})

test("preserves heading weight, covers the source bounds and chooses a free close corner", async () => {
  const title = { ...block, heading: true, x: 80, y: 0, width: 70, align: "center" as const,
    lineCount: 1, text: "My Day" }
  const sample = { ...layout, blocks: [title] }
  expect(closeCorner(sample, 150, 75)).toEqual({ top: 0, left: 0 })
  expect(placement(title, sample, 150, 75).fontSize).toBeGreaterThan(placement(block, layout, 150, 75).fontSize)
  vi.mocked(invoke).mockResolvedValue(sample)
  render(<TranslationOverlay />)
  const heading = (await screen.findByText("My Day")).parentElement!
  expect(heading.style.textAlign).toBe("center")
  expect(heading.style.fontWeight).toBe("700")
  expect(heading.style.backgroundColor).toBe("rgb(240, 235, 230)")
  expect(heading.style.borderRadius).toBeTruthy()
  expect(screen.getByRole("main").classList.contains("overflow-hidden")).toBe(true)
  expect(screen.getByRole("main").querySelectorAll("div[aria-hidden=true]")).toHaveLength(1)
})

test("fits the entire centered paragraph against one continuous mask", async () => {
  vi.stubGlobal("innerWidth", 472)
  vi.stubGlobal("innerHeight", 715)
  const paragraph = { ...block, x: 8, y: 90, width: 451, height: 625, lineHeight: 25,
    lineCount: 19, align: "center", text: "Body and closing sentence." }
  vi.mocked(invoke).mockResolvedValue({ width: 472, height: 715, blocks: [paragraph] })
  vi.spyOn(HTMLSpanElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLSpanElement) {
    const style = this.parentElement!.style
    const size = parseFloat(style.fontSize)
    const lines = size > 29 ? 20 : 17
    return { height: lines * size * Number(style.lineHeight) } as DOMRect
  })
  render(<TranslationOverlay />)
  const text = await screen.findByText(paragraph.text)
  const node = text.parentElement!
  expect(parseFloat(node.style.fontSize)).toBeCloseTo(29, 0)
  expect(text.getBoundingClientRect().height).toBeGreaterThan(610)
  expect(text.getBoundingClientRect().height).toBeLessThanOrEqual(626)
  expect(node.style.minHeight).toBe("626px")
  expect(node.style.textAlign).toBe("center")
  expect(node.style.backgroundColor).toBe("rgb(240, 235, 230)")
  expect(screen.getByRole("main").querySelectorAll("div[aria-hidden=true]")).toHaveLength(1)
})

test("review requires explicit approval and cancels its own request on unmount", async () => {
  vi.mocked(readGeminiSettings).mockResolvedValue({ sessionId: 7, nextRequestId: 4, preferences: { modelId: "test", targetLanguage: "uk" }, credentialStatus: "configured", settingsError: null })
  vi.mocked(invoke).mockReturnValue(new Promise(() => {}))
  vi.mocked(cancelAnalysis).mockResolvedValue()
  const { unmount } = render(<TranslationReview language="uk" sessionId={11} disabled={false} running={false} setRunning={vi.fn()} />)
  expect(invoke).not.toHaveBeenCalled()
  fireEvent.click(screen.getByText("Translate text with Gemini"))
  await waitFor(() => expect(invoke).toHaveBeenCalledWith("translate_region", {
    sessionId: 7, requestId: 4, captureSessionId: 11, language: "uk", approved: true,
  }))
  unmount()
  expect(cancelAnalysis).toHaveBeenCalledWith({ sessionId: 7, requestId: 4 })
})
