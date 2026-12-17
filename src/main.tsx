import { StrictMode } from "react"
import { createRoot } from "react-dom/client"
import { Assistant } from "@/assistant"
import "./index.css"

createRoot(document.getElementById("root")!).render(<StrictMode><Assistant /></StrictMode>)
