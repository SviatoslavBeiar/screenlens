import { AnnotationLayer } from "@/annotation-layer"
import { SmartOverlay } from "@/smart-overlay"
import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import { Assistant } from "@/assistant"
import { Overlay } from "@/overlay"
import { TranslationOverlay } from "@/translation-overlay"
import "./index.css"

const marks = new URLSearchParams(location.search).has("marks")
const smart = new URLSearchParams(location.search).has("smart")
const translation = new URLSearchParams(location.search).has("translation")
const overlay = new URLSearchParams(location.search).has("overlay")
document.documentElement.classList.add(marks || smart || translation || overlay ? "capture-overlay" : "assistant-theme")
createRoot(document.getElementById("root")!).render(<StrictMode>{marks ? <AnnotationLayer /> : smart ? <SmartOverlay /> : translation ? <TranslationOverlay /> : overlay ? <Overlay /> : <Assistant />}</StrictMode>)
