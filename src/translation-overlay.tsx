import { invoke } from "@tauri-apps/api/core"
import { useEffect, useLayoutEffect, useRef, useState } from "react"

type Color = [number, number, number]
type Bounds = { x: number; y: number; width: number; height: number }
type Block = Bounds & {
  id: number; text: string; heading: boolean; lineCount: number
  background: Color; lineHeight: number; align: "left" | "center" | "right"
}

// Choose the higher WCAG contrast ratio against the opaque sampled background.
export function foreground(background: Color) {
  const [red, green, blue] = background.map(channel => {
    const value = channel / 255
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  })
  const luminance = 0.2126 * red + 0.7152 * green + 0.0722 * blue
  return (luminance + 0.05) / 0.05 >= 1.05 / (luminance + 0.05) ? "#000" : "#fff"
}
type Layout = { width: number; height: number; blocks: Block[] }

// The native window is exactly the physical crop. Use its CSS viewport for scaling.
export function placement(block: Block, layout: Layout, width: number, height: number) {
  const scaleX = width / layout.width
  const scaleY = height / layout.height
  const left = Math.max(0, block.x - 2)
  const top = Math.max(0, block.y - 1)
  const right = Math.min(layout.width, block.x + block.width + 2)
  let bottom = Math.min(layout.height, block.y + block.height + (block.lineCount > 1 ? 0 : block.lineHeight * 0.65) + 1)
  for (const other of layout.blocks) {
    if (other.id === block.id) continue
    if (other.y > block.y && other.x < right && other.x + other.width > left) {
      bottom = Math.min(bottom, other.y - 1)
    }
  }
  const sourceSize = block.lineHeight * scaleY * (block.heading ? 1.12 : 1.06)
  const fontSize = Math.max(10, Math.min(block.heading ? 72 : 48, sourceSize))
  return {
    left: left * scaleX, top: top * scaleY,
    width: Math.max(1, right - left) * scaleX,
    maxHeight: Math.max(1, bottom - top) * scaleY,
    fontSize,
  }
}

// Prefer a clear corner. Reserve the button's width if every corner has text.
export function closeCorner(layout: Layout, width: number, height: number) {
  const boxes = layout.blocks.map(block => placement(block, layout, width, height))
  const corners = [
    { top: 0, right: 0 }, { top: 0, left: 0 },
    { bottom: 0, right: 0 }, { bottom: 0, left: 0 },
  ]
  return corners.find(corner => boxes.every(box => {
    const clearX = corner.right === 0 ? box.left + box.width <= width - 22 : box.left >= 22
    const clearY = corner.top === 0 ? box.top >= 22 : box.top + box.maxHeight <= height - 22
    return clearX || clearY
  }))
}

function TranslationParagraph({ block, layout, width, height, reserve }: {
  block: Block; layout: Layout; width: number; height: number; reserve: boolean
}) {
  const ref = useRef<HTMLDivElement>(null)
  const box = placement(block, layout, width, height)
  const backgroundColor = "rgb(" + block.background.join(",") + ")"
  const paddingRight = reserve && box.top < 22 && box.left + box.width > width - 22 ? 22 : 2
  useLayoutEffect(() => {
    const node = ref.current!
    const content = node.firstElementChild as HTMLElement
    const multi = block.lineCount > 1
    const minimum = Math.max(10, box.fontSize * 0.8)
    const maximum = multi ? Math.min(48, box.fontSize * 1.2) : box.fontSize
    // Measure unconstrained wrapped text, independent of the mask's fixed height.
    const measure = (size: number, spacing: number) => {
      node.style.fontSize = size + "px"
      node.style.lineHeight = String(spacing)
      return content.getBoundingClientRect().height
    }
    const tight = multi ? 1.12 : 1.08
    let size = maximum
    let used = measure(size, tight)
    if (used > box.maxHeight) {
      let low = minimum
      let high = maximum
      while (high - low > 0.25) {
        const mid = (low + high) / 2
        if (measure(mid, tight) <= box.maxHeight) low = mid
        else high = mid
      }
      size = low
      used = measure(size, tight)
    }
    if (multi && used > 0 && used < box.maxHeight) {
      const spacing = Math.min(1.35, tight * box.maxHeight / used)
      if (measure(size, spacing) > box.maxHeight) measure(size, Math.max(tight, spacing - 0.02))
    }
  }, [block, box.width, box.maxHeight, box.fontSize, paddingRight])
  return <div ref={ref} dir="auto" title={block.text}
    style={{ ...box, backgroundColor, paddingRight, color: foreground(block.background), textAlign: block.align,
      minHeight: Math.min(box.maxHeight, (block.height + 2) * height / layout.height),
      borderRadius: Math.min(10, box.fontSize * 0.25),
      fontWeight: block.heading ? 700 : 400, textWrap: block.heading ? "balance" : "pretty" }}
    className="absolute overflow-auto pl-[2px] whitespace-pre-wrap wrap-anywhere [scrollbar-width:none]">
    <span className="block">{block.text}</span>
  </div>
}

export function TranslationOverlay() {
  const [layout, setLayout] = useState<Layout>()
  const [{ width, height }, setViewport] = useState({ width: innerWidth, height: innerHeight })
  const [failure, setFailure] = useState(false)
  function close() {
    void invoke("close_translation").catch(() => setFailure(true))
  }
  useEffect(() => {
    let active = true
    void invoke<Layout>("translation_layout").then(value => {
      if (active) setLayout(value)
    }).catch(() => { if (active) close() })
    function escape(event: KeyboardEvent) { if (event.key === "Escape") close() }
    function resize() { setViewport({ width: innerWidth, height: innerHeight }) }
    window.addEventListener("resize", resize)
    resize()
    window.addEventListener("keydown", escape)
    return () => {
      active = false
      window.removeEventListener("keydown", escape)
      window.removeEventListener("resize", resize)
    }
  }, [])
  useEffect(() => {
    if (layout) void invoke("translation_ready").catch(close)
  }, [layout])
  if (!layout) return null
  const corner = closeCorner(layout, width, height)
  return <main className="fixed inset-0 overflow-hidden" aria-label="Static translation">
    {layout.blocks.map(block => <TranslationParagraph key={block.id} block={block} layout={layout}
      width={width} height={height} reserve={!corner} />)}
    <div aria-hidden="true" className="pointer-events-none absolute inset-0 ring-1 ring-inset ring-[#38e8ff]/40" />
    <button type="button" onClick={close} aria-label="Close translation" title="Close translation (Esc)"
      style={corner ?? { top: 0, right: 0 }}
      className="absolute grid size-5 place-items-center rounded border border-white/60 bg-[#101923] text-sm leading-none text-white">×</button>
    {failure && <p role="alert" className="absolute bottom-0 bg-black text-white">Close failed. Use Alt+F4.</p>}
  </main>
}
