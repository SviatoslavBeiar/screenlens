import { invoke } from "@tauri-apps/api/core"
import { GripVertical } from "lucide-react"
import { writeText } from "@tauri-apps/plugin-clipboard-manager"
import { useEffect, useRef, useState } from "react"
import { geminiError } from "@/gemini-ipc"

import { colors } from "@/annotation-layer"
const labels = { explain: "Explain further", alternative: "Alternative solution", troubleshoot: "Troubleshooting steps", test: "Generate test" }
type Action = keyof typeof labels
type Finding = {
  id: number; title: string; explanation: string; suggestion?: string
  severity: keyof typeof colors; uncertain: boolean; actions: Action[]
  bounds?: [number, number, number, number]
}
type Analysis = { category: "code" | "quiz" | "logs" | "general"; summary: string; annotations: Finding[] }

export function SmartOverlay() {
  const [data,setData] = useState<Analysis>()
  const [index,select] = useState(0)
  const offset = useRef<[number,number]>(undefined)
  const frame = useRef<number>(undefined)
  function sync(active:number, compact:boolean, drag?:[number,number]) {
    void invoke("update_panel",{active,collapsed:compact,offset:drag ?? null})
      .catch(()=>fail("Could not reposition the panel. Close and recapture."))
  }
  const [error,fail] = useState("")
  const [collapsed,collapse] = useState(false)
  const [pending,setPending] = useState<Action>()
  const [running,run] = useState(false)
  const [reply,show] = useState("")
  const generation = useRef(0)
  function close() {
    generation.current++
    void invoke("close_translation").catch(()=>fail("Close failed. Press Alt+F4."))
  }
  useEffect(()=>{
    let active = true
    function key(e: KeyboardEvent) { if(e.key==="Escape") close() }
    window.addEventListener("keydown",key)
    void invoke<{smart: Analysis}>("translation_layout").then(({smart})=>{
      if(active && smart) setData(smart)
      else if(active) close()
    }).catch(()=>{ if(active) close() })
    return ()=>{
      active=false
      generation.current++
      window.removeEventListener("keydown",key)
      if(frame.current !== undefined) cancelAnimationFrame(frame.current)
    }
  },[])
  useEffect(()=>{ if(data) void invoke("translation_ready").catch(close) },[data])
  if(!data) return null
  const {annotations,category,summary}=data
  const item=annotations[index]
  const color=colors[item?.severity ?? "info"]
  function move(next:number){
    sync(next,false)
    select(next); setPending(undefined); show(""); fail(""); collapse(false)
  }
  async function send(){
    if(!pending || running) return
    const id=++generation.current
    run(true); fail(""); show(""); setPending(undefined)
    try {
      const result=await invoke<string>("smart_action",{id:item.id,action:pending,approved:true})
      if(id===generation.current) show(result)
    } catch(e){ if(id===generation.current) fail(geminiError(e)) }
    finally { if(id===generation.current) run(false) }
  }
  function copy(text:string){ void writeText(text).then(()=>fail("Copied")).catch(()=>fail("Copy failed")) }
  return <main className="fixed inset-0 overflow-hidden text-xs text-white">
    <section style={{borderColor:color}} className="absolute inset-0 overflow-auto rounded-lg border bg-[#101923] shadow-xl [overflow-wrap:anywhere] [&_button]:cursor-pointer [&_button]:rounded [&_button]:bg-white/10 [&_button]:px-2 [&_button]:py-1 [&_button:hover]:bg-white/20 [&_button:disabled]:opacity-50">
      <header className="sticky top-0 flex h-[42px] cursor-grab touch-none select-none items-center gap-1 bg-[#101923] px-1 active:cursor-grabbing"
        aria-label="Drag to move"
        onPointerDown={e=>{
          if(e.button!==0 || (e.target as Element).closest("button")) return
          e.currentTarget.setPointerCapture(e.pointerId)
          offset.current=[e.clientX,e.clientY]
        }}
        onPointerMove={e=>{
          if(!e.currentTarget.hasPointerCapture(e.pointerId) || !offset.current || frame.current!==undefined) return
          frame.current=requestAnimationFrame(()=>{
            frame.current=undefined
            if(offset.current) sync(index,collapsed,offset.current)
          })
        }}
        onPointerUp={()=>{if(offset.current) sync(index,collapsed,offset.current); offset.current=undefined}}
        onLostPointerCapture={()=>{offset.current=undefined}}>
        <button aria-label="Close Smart Overlay" onClick={close}>×</button>
        <button aria-label="Toggle details" aria-expanded={!collapsed} onClick={()=>{sync(index,!collapsed);collapse(!collapsed)}}>{collapsed ? "+" : "−"}</button>
        <GripVertical size={14} className="shrink-0 text-slate-400" aria-hidden="true" />
        <strong className="mr-auto min-w-0 flex-1 truncate capitalize" style={{color}}>{category}</strong>
        {annotations.map((a,i)=><button key={a.id} aria-label={a.title} aria-pressed={i===index} disabled={running}
          style={{paddingInline:6,color:colors[a.severity],outline:i===index?"1px solid":undefined}} onClick={()=>move(i)}>{i+1}</button>)}
      </header>
      {!collapsed && <div className="grid gap-2 p-3 leading-relaxed">
        <p className="text-slate-300">{summary}</p>
        {item && <>
          <h2 className="text-sm font-bold" style={{color}}>{item.uncertain && "Uncertain · "}{item.title}</h2>
          {!item.bounds && <p>Text only · no reliable highlight</p>}
          <p>{item.explanation}</p>
          {item.suggestion && <pre className="whitespace-pre-wrap rounded bg-black/30 p-2">{item.suggestion}</pre>}
          <div className="flex flex-wrap gap-1">
            <button onClick={()=>copy(item.explanation)}>Copy explanation</button>
            {item.suggestion && <button onClick={()=>copy(item.suggestion!)}>{category==="logs"?"Copy suggested command":category==="code"?"Copy fix":"Copy suggestion"}</button>}
          </div>
          {running ? <><p role="status">Waiting for Gemini…</p><button onClick={()=>void invoke("cancel_smart_action").catch(()=>fail("Cancellation failed"))}>Cancel request</button></> :
            pending ? <><p>Send the summary and this finding to Gemini for {labels[pending]}?</p>
              <button onClick={()=>void send()}>Send to Gemini</button><button onClick={()=>setPending(undefined)}>Back</button></> :
            item.actions.length>0 && <><p style={{color:colors.info}}>Ask Gemini</p><div className="flex flex-wrap gap-1">
              {item.actions.map(action=><button key={action} onClick={()=>setPending(action)}>{labels[action]}</button>)}
            </div></>}
          {reply && <p className="whitespace-pre-wrap">{reply}</p>}
        </>}
        {error && <p role="status">{error}</p>}
      </div>}
    </section>
  </main>
}
