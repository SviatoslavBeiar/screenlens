import { listen } from "@tauri-apps/api/event"
import { invoke } from "@tauri-apps/api/core"
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react"
import { afterEach, expect, test, vi } from "vitest"
import { AnnotationLayer, connector, Drawing, targetRect } from "@/annotation-layer"
import { SmartOverlay } from "@/smart-overlay"
import { TranslationReview } from "@/translation-review"
import { readGeminiSettings } from "@/gemini-ipc"

vi.mock("@tauri-apps/api/event",()=>({listen:vi.fn()}))
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }))
vi.mock("@/gemini-ipc", () => ({ readGeminiSettings: vi.fn(), geminiError: String }))
afterEach(()=>{cleanup();vi.resetAllMocks()})

test("signed physical crop coordinates clip to the original region",()=>{
  const crop={x:-1500,y:-800,width:900,height:600}
  expect(targetRect(crop,[-10,250,500,1100])).toEqual({x:-1275,y:-800,width:675,height:300})
})

test("connector follows panel movement and collapse without moving the target",()=>{
  const target={x:200,y:100,width:100,height:100}
  const panel={x:500,y:0,width:300,height:300}
  expect(connector(panel,target)).toEqual({x1:500,y1:150,x2:300,y2:150})
  expect(connector({...panel,height:44},target)).toEqual({x1:500,y1:44,x2:300,y2:100})
  expect(connector({...panel,x:-200},target)?.x2).toBe(200)
  expect(connector(target,target)).toBeUndefined()
})

test("a single arrow follows selection and numbered annotations stay visible",()=>{
  const scene={monitor:{x:-1200,y:0,width:1200,height:800},crop:{x:-1100,y:100,width:400,height:500},panel:{x:-500,y:50,width:300,height:300},active:0}
  const {container,rerender}=render(<Drawing scene={scene} targets={[[[0,0,100,500],"error"],[[500,0,600,500],"info"]]}/>)
  expect(container.querySelector("svg")?.getAttribute("viewBox")).toBe("-1200 0 1200 800")
  expect(container.querySelectorAll("line")).toHaveLength(1)
  expect(container.querySelector("line")?.getAttribute("y2")).toBe("125")
  rerender(<Drawing scene={{...scene,active:1}} targets={[[[0,0,100,500],"error"],[[500,0,600,500],"info"]]}/>)
  expect(container.querySelector("line")?.getAttribute("y2")).toBe("350")
  expect(container.querySelectorAll("circle")).toHaveLength(2)
})

test("smart capture review sends the image only after consent",async()=>{
  vi.mocked(readGeminiSettings).mockResolvedValue({sessionId:1,nextRequestId:2,preferences:{modelId:"fixture",targetLanguage:"en"},credentialStatus:"configured",settingsError:null})
  render(<TranslationReview smart language="en" sessionId={3} disabled={false} running={false} setRunning={vi.fn()} />)
  expect(invoke).not.toHaveBeenCalled()
  fireEvent.click(screen.getByText("Analyze image with Gemini"))
  await waitFor(()=>expect(invoke).toHaveBeenCalledWith("translate_region",expect.objectContaining({smart:true,approved:true,captureSessionId:3})))
})

test("renders inert findings, confirms follow-ups and ignores late replies after dismissal",async()=>{
  const item={id:1,title:"Check loop",severity:"error",explanation:"<script>unsafe</script>",bounds:[0,0,200,300],actions:["test"]}
  let finish!: (value:string)=>void
  vi.mocked(invoke).mockImplementation(async cmd=>{
    if(cmd==="translation_layout") return {smart:{category:"code",summary:"Summary",annotations:[item,{...item,id:2,title:"Details",uncertain:true,bounds:null,actions:[]}]}}
    if(cmd==="smart_action") return new Promise<string>(resolve=>{finish=resolve})
  })
  render(<SmartOverlay />)
  expect(await screen.findByText(item.explanation)).toBeTruthy()
  expect(document.querySelector("script")).toBeNull()
  fireEvent.click(screen.getByLabelText("Toggle details"))
  expect(screen.queryByText(item.explanation)).toBeNull()
  expect(invoke).toHaveBeenCalledWith("update_panel",{active:0,collapsed:true,offset:null})
  fireEvent.click(screen.getByLabelText("Details"))
  expect(invoke).toHaveBeenCalledWith("update_panel",{active:1,collapsed:false,offset:null})
  expect(screen.getByText(/Uncertain/)).toBeTruthy()
  expect(screen.queryByLabelText("Inspect highlight")).toBeNull()
  expect(screen.queryByText("Generate test")).toBeNull()
  fireEvent.click(screen.getByLabelText("Check loop"))
  fireEvent.click(screen.getByText("Generate test"))
  expect(invoke).not.toHaveBeenCalledWith("smart_action",expect.anything())
  fireEvent.click(screen.getByText("Send to Gemini"))
  expect(invoke).toHaveBeenCalledWith("smart_action",{id:1,action:"test",approved:true})
  fireEvent.click(screen.getByText("Cancel request"))
  expect(invoke).toHaveBeenCalledWith("cancel_smart_action")
  fireEvent.keyDown(window,{key:"Escape"})
  expect(invoke).toHaveBeenCalledWith("close_translation")
  finish("late result")
  await new Promise(resolve=>setTimeout(resolve,0))
  expect(screen.queryByText("late result")).toBeNull()
})

test("drawing layer subscribes before readiness and releases its listener on dismissal", async ()=>{
  const stop=vi.fn()
  vi.mocked(listen).mockResolvedValue(stop)
  const rect={x:0,y:0,width:900,height:600}
  vi.mocked(invoke).mockResolvedValue({scene:{monitor:rect,crop:rect,panel:rect,active:0},targets:[]})
  const {unmount}=render(<AnnotationLayer/>)
  await waitFor(()=>expect(invoke).toHaveBeenCalledWith("translation_ready"))
  expect(listen).toHaveBeenCalledWith("panel-change",expect.any(Function))
  expect(listen).toHaveBeenCalledBefore(vi.mocked(invoke))
  unmount()
  expect(stop).toHaveBeenCalledOnce()
})
