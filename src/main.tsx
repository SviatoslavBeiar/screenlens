import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import { Assistant } from "@/assistant"
import { Overlay } from "@/overlay"
import "./index.css"

const overlay = new URLSearchParams(location.search).has("overlay")
if (overlay) document.documentElement.classList.add("capture-overlay")
createRoot(document.getElementById("root")!).render(<StrictMode>{overlay ? <Overlay /> : <Assistant />}</StrictMode>)
