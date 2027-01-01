import { invoke, isTauri } from '@tauri-apps/api/core'
import type { HudTheme, Point, Telemetry, Widget } from './model'
import type { Locale } from './i18n'
import type { Units } from './widgets/telemetry-types'
import { demoData } from './widgets/demo'

export type Region = {
  id: string; kind: string; x: number; y: number; width: number; height: number
  baseWidth: number; baseHeight: number; at: Point; end: Point | null
}
export type Snapshot = { png: string; width: number; height: number; regions: Region[] }
export type PreviewRequest = {
  scene: { widgets: Widget[]; grid: boolean; editing: boolean; mobile?: boolean; safe?: number[]; theme: HudTheme; units?: Units; locale: Locale }
  data: Telemetry
  width: number; height: number; scale: number; tile: boolean
}

const results = new Map<string, Promise<Snapshot>>()

// Keep the renderer available for a newly opened editor or detail dialog.
// Cards removed by a filter or a game change should never start a stale render.
const queued: Array<() => void> = []
let available = 3
export async function thumbnail(request: PreviewRequest, current: () => boolean) {
  if (available > 0) available--
  else await new Promise<void>(resume => queued.push(resume))
  try {
    if (current()) return await snapshot(request)
  } finally {
    const resume = queued.shift()
    if (resume) resume()
    else available++
  }
}
function history(time: number) {
  return Array.from({ length: 101 }, (_, i) => {
    const t = Math.round(time - 12000 + i * 120)
    const data = demoData((t + 112000) % 112000)
    return { time: t, throttle: data.sample?.throttle, brake: data.sample?.brake,
      clutch: data.sample?.clutch, tc: data.tcActive, abs: data.absActive }
  })
}
export function snapshot(request: PreviewRequest) {
  const hasTrace = request.scene.widgets.some(w => w.type === 'extra' &&
    (w.key === 'inputs' || w.dashboard?.cells.some(cell => cell.key === 'inputs')))
  const data = { ...request.data, history: hasTrace ? history(request.data.sampleMs ?? 3200) : [] }
  // Track coordinates are needed only by the map. This keeps small card requests small.
  if (!request.scene.widgets.some(w => w.type === 'extra' && (w.key === 'map' || w.dashboard?.cells.some(c => c.key === 'map')))) {
    data.trackPath = undefined
  }
  const payload = { ...request, data }
  const key = JSON.stringify(payload)
  const cached = results.get(key)
  if (cached) return cached
  const task = isTauri() ? invoke<Snapshot>('render_preview', { request: payload })
    : fetch('/__hud_preview', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: key })
      .then(async response => {
        if (!response.ok) throw Error(await response.text())
        return await response.json() as Snapshot
      })
  results.set(key, task)
  if (results.size > 128) results.delete(results.keys().next().value!)
  task.catch(() => { if (results.get(key) === task) results.delete(key) })
  return task
}
