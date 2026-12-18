import { useEffect, useState } from "react"
import { onCaptureChanged } from "@/capture-ipc"

export function useCaptureState<T>(read: () => Promise<T>) {
  const [state, setState] = useState<T>()
  const [failed, setFailed] = useState(false)

  useEffect(() => {
    let active = true
    let revision = 0
    let stop: (() => void) | undefined
    async function refresh() {
      const request = ++revision
      try {
        const result = await read()
        if (active && request === revision) {
          setState(result)
          setFailed(false)
        }
      } catch {
        if (active && request === revision) {
          setState(undefined)
          setFailed(true)
        }
      }
    }
    void onCaptureChanged(refresh).then((unlisten) => {
      if (!active) {
        unlisten()
        return
      }
      stop = unlisten
      void refresh()
    }, refresh)
    return () => { active = false; stop?.() }
  }, [read])

  return { state, failed }
}
