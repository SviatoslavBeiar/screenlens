import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import { useEffect, useState } from "react"

export const colors = { error: "#ff636d", warning: "#ffbd47", success: "#46e79b", info: "#38e8ff" }
type Rect = { x: number; y: number; width: number; height: number }
type Scene = { monitor: Rect; crop: Rect; panel: Rect; active: number }
type Bounds = [number, number, number, number]
type Marks = { scene: Scene; targets: [Bounds | null, keyof typeof colors][] }

// Keep all calculations in physical desktop pixels. SVG maps this signed viewBox
// to the actual WebView viewport, including fractional Windows scaling.
export function targetRect(crop: Rect, bounds: Bounds) {
  const [t,l,b,r] = bounds.map(n => Math.max(0, Math.min(1000,n)) / 1000)
  return { x: crop.x + l * crop.width, y: crop.y + t * crop.height,
    width: (r-l) * crop.width, height: (b-t) * crop.height }
}

export function connector(panel: Rect, target: Rect) {
  function edges(a: number, aw: number, b: number, bw: number) {
    if (a+aw < b) return [a+aw,b]
    if (b+bw < a) return [a,b+bw]
    const mid = (Math.max(a,b) + Math.min(a+aw,b+bw)) / 2
    return [mid,mid]
  }
  const [x1,x2] = edges(panel.x,panel.width,target.x,target.width)
  const [y1,y2] = edges(panel.y,panel.height,target.y,target.height)
  return Math.hypot(x1-x2,y1-y2) > 8 ? {x1,x2,y1,y2} : undefined
}

export function Drawing({scene,targets}: Marks) {
  const {monitor,crop,panel,active} = scene
  const boxes = targets.map(([bounds]) => bounds && targetRect(crop,bounds))
  const selected = boxes[active]
  const arrow = selected && connector(panel,selected)
  const accent = selected && colors[targets[active][1]]
  const scale = monitor.width / Math.max(1,innerWidth)
  const radius = 9 * scale
  return <svg className="fixed inset-0 size-full pointer-events-none" preserveAspectRatio="none"
    viewBox={[monitor.x,monitor.y,monitor.width,monitor.height].join(" ")}>
    <defs>
      <clipPath id="crop"><rect {...crop}/></clipPath>
      <marker id="tip" markerWidth="7" markerHeight="7" refX="6" refY="3" orient="auto">
        <path fill={accent ?? undefined} d="M0 0 L6 3 L0 6Z"/>
      </marker>
    </defs>
    <g clipPath="url(#crop)">
      {boxes.map((box,i)=>{
        if (!box) return null
        const color = colors[targets[i][1]]
        return <g key={i} opacity={i===active ? 1 : 0.6}>
          <rect {...box} rx={4*scale} stroke="#101923" strokeWidth={4*scale} fill="none"/>
          <rect {...box} rx={4*scale} stroke={color} strokeWidth={2*scale} fill={color+"15"}/>
        </g>
      })}
    </g>
    {arrow && <line {...arrow} stroke={accent ?? undefined} strokeWidth={1.6*scale} markerEnd="url(#tip)"/>}
    {boxes.map((box,i)=>{
      if (!box) return null
      const x = Math.max(monitor.x+radius, Math.min(box.x,monitor.x+monitor.width-radius))
      const y = Math.max(monitor.y+radius, Math.min(box.y,monitor.y+monitor.height-radius))
      return <g key={i} opacity={i===active ? 1 : 0.8}>
        <circle cx={x} cy={y} r={radius} fill={colors[targets[i][1]]} stroke="#101923"/>
        <text x={x} y={y} textAnchor="middle" dominantBaseline="central" fontWeight="bold" fontSize={12*scale} fill="#101923">{i+1}</text>
      </g>
    })}
  </svg>
}

export function AnnotationLayer() {
  const [marks,setMarks] = useState<Marks>()
  useEffect(()=>{
    let active = true
    let stop: (()=>void) | undefined
    async function init(){
      const unlisten = await listen<Scene>("panel-change",({payload})=>{
        if(active) setMarks(current=>current && {...current,scene:payload})
      })
      if(!active) return unlisten()
      stop = unlisten
      const layout = await invoke<Marks>("marks_layout")
      if(active) setMarks(layout)
    }
    void init().catch(()=>{ if(active) void invoke("close_translation") })
    return ()=>{ active=false; stop?.() }
  },[])
  const ready = Boolean(marks)
  useEffect(()=>{ if(ready) void invoke("translation_ready").catch(()=>invoke("close_translation")) },[ready])
  return marks && <Drawing {...marks}/>
}
