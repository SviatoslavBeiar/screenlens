import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import { Assistant } from "@/assistant"
import { Overlay } from "@/overlay"
import { TranslationOverlay } from "@/translation-overlay"
import "./index.css"

const translation = new URLSearchParams(location.search).has("translation")
const overlay = new URLSearchParams(location.search).has("overlay")
document.documentElement.classList.add(translation || overlay ? "capture-overlay" : "assistant-theme")
createRoot(document.getElementById("root")!).render(<StrictMode>{translation ? <TranslationOverlay /> : overlay ? <Overlay /> : <Assistant />}</StrictMode>)
