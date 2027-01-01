import type { Locale } from './i18n'
import { defaultPageBindings, validPageBindings, type PageBindings } from './page-bindings'
import { validPageRoutes, type PageRoute } from './page-routes'
import { addons, type Options } from './widgets/addons'
import { validateWidgetOptions } from './widgets/catalog'
import { isDashboard, validDashboard, type Dashboard } from './widgets/dashboard'
import { defaultUnits, type Metrics, type TrackPath, type Units } from './widgets/telemetry-types'
export type Point = { x: number; y: number }
export type Size = { width: number; height: number }
export const minWidgetScale = .05
export const maxWidgetScale = 64
export type Signal = 'tcActive' | 'absActive'
export type Lamp = {
  signal: Signal
  color: string
  size: number
  idle: boolean
  backgroundOpacity?: number
  showBorder?: boolean
  labelScale?: number
}
export type Assist = { type: 'assist'; id: string; at: Point; lamps: Lamp[] }
export type Guide = {
  type: 'guide'
  id: string
  at: Point
  end: Point | null
  thickness?: number
  color: string
  opacity: number
  enabled?: boolean
}
export type Extra = {
  type: 'extra'
  id: string
  key: string
  at: Point
  options: Options
  dashboard?: Dashboard
  enabled?: boolean
  scale?: number
  frame?: Size
  locked?: boolean
  opacity?: number
  accent?: string
}
export type Widget = Assist | Guide | Extra

export type GuideLayout = { aspect: number; widgets: Guide[] }
export const guidePresets = {
  markers: 'Свободные метки',
  grid: 'Перспективная сетка',
  gates: 'Ворота',
  off: 'Выключено',
} as const
export type GuidePreset = keyof typeof guidePresets
type BuiltInPreset = 'grid' | 'gates'
export type View = GuideLayout & {
  preset?: GuidePreset
  presets?: Partial<Record<BuiltInPreset, GuideLayout>>
}
export type Car = { active: string; views: Record<string, View> }
export type HudTheme = 'classic' | 'gt90'

export type Layout = {
  name: string
  theme?: HudTheme
  widgets: Assist[]
  assistPositions?: Partial<Record<'combined' | 'tc' | 'abs', Point>>
  extras?: Extra[]
  guideMode: GuidePreset | 'car-view'
  assistEnabled?: boolean
  edgeToEdge?: boolean
  protectCutout?: boolean
}
export type Config = {
  version: 2
  locale?: Locale
  shortcut: string
  visibilityShortcut: string
  pageBindings?: PageBindings
  pageRoutes?: PageRoute[]
  hudEnabled: boolean
  units: Units
  activeLayoutId: string
  layouts: Record<string, Layout>
  cars: Record<string, Car>
}
export type Telemetry = {
  phase:
    'waiting' | 'live' | 'paused' | 'replay' | 'stale' | 'unsupported' | 'demo'
  carModel: string
  tcActive: boolean | null
  absActive: boolean | null
  lastRiseMs: number | null
  received: number
  skipped: number
  maxIntervalMs: number
  sample?: Metrics | null
  sampleMs?: number | null
  sourceEpoch?: number | null
  trackPathId?: number | null
  trackPath?: TrackPath | null
}
export type Frame = {
  pageOffset: number
  pageOffsets?: Record<string, number>
  telemetry: Telemetry
  editing: boolean
  demo: boolean
  gameAvailable: boolean
  simulator: 'assettoCorsa' | 'competizione' | null
  aspect: number
  viewportWidth?: number
  hudVisible: boolean
  latencyP95Ms: number | null
  notice: string
}
export const initialFrame = (): Frame => ({
  pageOffset: 0,
  telemetry: {
    phase: 'waiting',
    carModel: '',
    tcActive: null,
    absActive: null,
    lastRiseMs: null,
    received: 0,
    skipped: 0,
    maxIntervalMs: 0,
  },
  editing: false,
  demo: false,
  gameAvailable: false,
  simulator: null,
  aspect: 16 / 9,
  hudVisible: false,
  latencyP95Ms: null,
  notice: '',
})
export const labels: Record<Signal, string> = {
  tcActive: 'TC',
  absActive: 'ABS',
}
export const phaseNames: Record<Telemetry['phase'], string> = {
  waiting: 'Ожидание игры',
  live: 'На трассе',
  paused: 'Пауза',
  replay: 'Повтор',
  stale: 'Нет свежих данных',
  unsupported: 'Несовместимая версия',
  demo: 'Деморежим',
}
export function newLayout(name: string): Layout {
  return {
    name,
    guideMode: 'car-view',
    widgets: [
      {
        type: 'assist',
        id: 'assists',
        at: { x: 0.5, y: 0.78 },
        lamps: [
          { signal: 'tcActive', color: '#c7f464', size: 36, idle: false },
          { signal: 'absActive', color: '#ffb761', size: 36, idle: false },
        ],
      },
    ],
  }
}
export function defaults(): Config {
  return {
    version: 2,
    shortcut: 'Ctrl+Shift+F10',
    visibilityShortcut: 'Ctrl+Shift+F9',
    hudEnabled: true,
    units: { ...defaultUnits },
    activeLayoutId: 'default',
    layouts: { default: { ...newLayout('Основная'), theme: 'gt90' } },
    cars: {},
  }
}
export function activeLayout(c: Config): Layout {
  return c.layouts[c.activeLayoutId]
}
export function newGuide(
  kind: 'point' | 'line',
  at: Point = { x: 0.5, y: 0.55 },
): Guide {
  return {
    type: 'guide',
    id: crypto.randomUUID(),
    at,
    end: kind === 'line' ? { x: at.x + 0.04, y: at.y } : null,
    color: '#c7f464',
    opacity: 0.8,
  }
}
export function starterGuides() {
  return [
    newGuide('line', { x: 0.26, y: 0.65 }),
    newGuide('line', { x: 0.7, y: 0.65 }),
  ]
}
export function copy<T>(v: T): T {
  return JSON.parse(JSON.stringify(v))
}
export function ensureView(
  c: Config,
  car: string,
  name: string,
  aspect: number,
): View {
  name = name.trim()
  if (!car || !name || !safeKey(car) || !safeKey(name))
    throw Error('Укажите другое имя вида.')
  if (!Object.hasOwn(c.cars, car)) c.cars[car] = { active: name, views: {} }
  const profile = c.cars[car]
  profile.active = name
  if (!Object.hasOwn(profile.views, name))
    profile.views[name] = { aspect, widgets: [] }
  return profile.views[name]
}
export function activeView(c: Config, car: string) {
  const p = safeKey(car) ? c.cars[car] : undefined
  return p?.views[p.active]
}
export function compatible(aspect: number, current: number) {
  return Math.abs(aspect / current - 1) < 0.012
}

export function activeGuideLayout(
  view: View | undefined,
  mode = view?.preset ?? 'markers',
): GuideLayout | undefined {
  if (!view || mode === 'off') return
  if (mode === 'grid' || mode === 'gates') return view.presets?.[mode]
  return view
}
export function guideMode(layout: Layout, view?: View): GuidePreset {
  return layout.guideMode === 'car-view' ? view?.preset ?? 'markers' : layout.guideMode
}
export function markersFor(c: Config, car: string, aspect: number): Guide[] {
  const view = activeView(c, car)
  const layout = activeGuideLayout(view, guideMode(activeLayout(c), view))
  if (!layout || !compatible(layout.aspect, aspect)) return []
  return layout.widgets.some((w) => w.enabled === false)
    ? layout.widgets.filter((w) => w.enabled !== false)
    : layout.widgets
}
export function setGuidePreset(
  view: View,
  preset: GuidePreset,
  aspect: number,
) {
  if (preset === 'markers' && view.widgets.length === 0) {
    view.widgets = starterGuides()
    view.aspect = aspect
  }
  if ((preset === 'grid' || preset === 'gates') && !view.presets?.[preset]) {
    const rails: [Point, Point][] =
      preset === 'grid'
        ? [
            [
              { x: 0.29, y: 0.73 },
              { x: 0.44, y: 0.46 },
            ],
            [
              { x: 0.72, y: 0.73 },
              { x: 0.58, y: 0.46 },
            ],
          ]
        : [
            [
              { x: 0.38, y: 0.51 },
              { x: 0.425, y: 0.51 },
            ],
            [
              { x: 0.59, y: 0.51 },
              { x: 0.635, y: 0.51 },
            ],
          ]
    const widgets = rails.map(([at, end]): Guide => ({
      ...newGuide('line', at),
      end,
      color: '#e2f3e9',
      opacity: preset === 'grid' ? 0.45 : 0.65,
    }))
    view.presets = { ...view.presets, [preset]: { aspect, widgets } }
  }
  view.preset = preset
}

export function removeGuidePreset(
  view: View,
  preset: Exclude<GuidePreset, 'off'>,
) {
  if (preset === 'markers') view.widgets = []
  else if (view.presets) delete view.presets[preset]
  if ((view.preset ?? 'markers') === preset) view.preset = 'off'
}

export function splitAssist(c: Layout) {
  const index = c.widgets.findIndex((w) => w.lamps.length === 2)
  if (index < 0) return
  const widget = c.widgets[index]
  const tc = widget.lamps.find((lamp) => lamp.signal === 'tcActive')!
  const abs = widget.lamps.find((lamp) => lamp.signal === 'absActive')!
  const saved = c.assistPositions
  c.assistPositions = { ...saved, combined: { ...widget.at } }
  const tcAt = saved?.tc ?? widget.at
  const absAt = saved?.abs ?? {
    x: tcAt.x + (tcAt.x > 0.83 ? -0.12 : 0.12),
    y: tcAt.y,
  }
  c.widgets = [
    { ...widget, at: { ...tcAt }, lamps: [tc] },
    { ...widget, id: crypto.randomUUID(), at: { ...absAt }, lamps: [abs] },
  ]
}
export function joinAssist(c: Layout) {
  if (c.widgets.length < 2) return
  const tc = c.widgets.find((w) => w.lamps[0].signal === 'tcActive')!
  const abs = c.widgets.find((w) => w.lamps[0].signal === 'absActive')!
  const saved = c.assistPositions
  c.assistPositions = { ...saved, tc: { ...tc.at }, abs: { ...abs.at } }
  c.widgets = [
    {
      ...tc,
      at: { ...(saved?.combined ?? tc.at) },
      lamps: [...tc.lamps, ...abs.lamps],
    },
  ]
}
export const clamp = (n: number, lo = 0, hi = 1) =>
  Math.min(hi, Math.max(lo, n))
export function move(
  w: Widget,
  by: Point,
  handle: 'body' | 'at' | 'end' = 'body',
) {
  if (w.type === 'extra' && w.locked) return
  if (w.type === 'guide' && handle !== 'body') {
    const p = handle === 'at' ? w.at : w.end
    if (p) {
      p.x = clamp(p.x + by.x)
      p.y = clamp(p.y + by.y)
    }
    return
  }
  const points = w.type === 'guide' && w.end ? [w.at, w.end] : [w.at]
  for (const axis of ['x', 'y'] as const) {
    const vals = points.map((p) => p[axis])
    const d = clamp(by[axis], -Math.min(...vals), 1 - Math.max(...vals))
    for (const p of points) p[axis] += d
  }
}
function safeKey(name: string) {
  return (
    name.length > 0 &&
    name.length <= 128 &&
    !['__proto__', 'constructor', 'prototype'].includes(name)
  )
}
const finite = (n: unknown, min: number, max: number) =>
  typeof n === 'number' && Number.isFinite(n) && n >= min && n <= max
const fraction = (n: number) => finite(n, 0, 1) && n > 0
const color = (s: unknown) => typeof s === 'string' && /^#[0-9a-f]{6}$/i.test(s)
const pt = (p: Point) => p && finite(p.x, 0, 1) && finite(p.y, 0, 1)
function visibilityShortcutFor(shortcut: string) {
  const ctrlAliases = ['control', 'commandorcontrol', 'commandorctrl', 'cmdorctrl', 'cmdorcontrol']
  const parts = shortcut.toLowerCase().split('+').map((key) => key.trim())
  const normalized = new Set(parts.map((key) => ctrlAliases.includes(key) ? 'ctrl' : key))
  return [...normalized].sort().join('+') === 'ctrl+f9+shift' ? 'Ctrl+Shift+F8' : 'Ctrl+Shift+F9'
}
function validGuideLayout(layout: GuideLayout, ids: Set<unknown>) {
  if (
    !layout ||
    !finite(layout.aspect, 0.1, 10) ||
    !Array.isArray(layout.widgets)
  )
    return false
  const scope = new Set(ids)
  return layout.widgets.every((w) => {
    if (
      !w ||
      w.type !== 'guide' ||
      !pt(w.at) ||
      (w.end !== null && !pt(w.end)) ||
      !color(w.color) ||
      !finite(w.opacity, 0.1, 1) ||
      (w.thickness !== undefined && !finite(w.thickness, 1, 16)) ||
      (w.enabled !== undefined && typeof w.enabled !== 'boolean') ||
      typeof w.id !== 'string' ||
      !w.id ||
      scope.has(w.id)
    )
      return false
    scope.add(w.id)
    return true
  })
}
export function parseConfig(raw: unknown): Config {
  try {
    const input = raw as Config | (Pick<Config, 'cars' | 'shortcut'> &
      Pick<Layout, 'widgets' | 'extras' | 'assistPositions'> & { version: 1 })
    const c: Config = input.version === 1
      ? {
          ...defaults(),
          shortcut: input.shortcut,
          visibilityShortcut: visibilityShortcutFor(input.shortcut),
          cars: input.cars,
          layouts: {
            default: {
              ...newLayout('Основная'),
              widgets: input.widgets,
              extras: input.extras,
              assistPositions: input.assistPositions,
            },
          },
        }
      : input
    if (
      c.version !== 2 ||
      (c.locale !== undefined && c.locale !== 'ru' && c.locale !== 'en') ||
      typeof c.shortcut !== 'string' ||
      typeof c.visibilityShortcut !== 'string' ||
      (c.pageBindings !== undefined && !validPageBindings(c.pageBindings)) ||
      (c.pageRoutes !== undefined && !validPageRoutes(c.pageRoutes, c.pageBindings ?? defaultPageBindings, c.shortcut, c.visibilityShortcut)) ||
      typeof c.hudEnabled !== 'boolean' ||
      !['kmh', 'mph'].includes(c.units?.speed) ||
      !['psi', 'kpa'].includes(c.units?.pressure) ||
      !['c', 'f'].includes(c.units?.temperature) ||
      !c.layouts ||
      Array.isArray(c.layouts) ||
      typeof c.layouts !== 'object' ||
      typeof c.activeLayoutId !== 'string' ||
      !Object.hasOwn(c.layouts, c.activeLayoutId) ||
      !c.cars ||
      Array.isArray(c.cars) ||
      typeof c.cars !== 'object'
    )
      throw 0
    const ids = new Set<unknown>()
    for (const [id, layout] of Object.entries(c.layouts)) {
      if (!safeKey(id)) throw 0
      for (const widgetId of validateLayout(layout)) ids.add(widgetId)
    }
    for (const [model, car] of Object.entries(c.cars)) {
      if (
        !safeKey(model) ||
        !safeKey(car.active) ||
        !Object.hasOwn(car.views, car.active)
      )
        throw 0
      for (const [name, v] of Object.entries(car.views)) {
        if (
          !safeKey(name) ||
          !validGuideLayout(v, ids) ||
          (v.preset !== undefined && !Object.hasOwn(guidePresets, v.preset))
        )
          throw 0
        if (v.presets !== undefined) {
          if (
            !v.presets ||
            Array.isArray(v.presets) ||
            typeof v.presets !== 'object'
          )
            throw 0
          for (const [preset, layout] of Object.entries(v.presets)) {
            if (
              (preset !== 'grid' && preset !== 'gates') ||
              !validGuideLayout(layout, ids) ||
              layout.widgets.length !== 2 ||
              !layout.widgets.every((w) => w.end)
            )
              throw 0
          }
        }
        if (
          (v.preset === 'grid' || v.preset === 'gates') &&
          !v.presets?.[v.preset]
        )
          throw 0
      }
    }
    return c
  } catch {
    throw Error(
      'Профиль повреждён или использует неподдерживаемый формат. Сохранение заблокировано.',
    )
  }
}

function validateLayout(layout: Layout) {
  if (
    !layout || typeof layout.name !== 'string' || !layout.name.trim() ||
    layout.name.length > 64 || !Array.isArray(layout.widgets) ||
    (layout.theme !== undefined && layout.theme !== 'classic' && layout.theme !== 'gt90') ||
    (layout.guideMode !== 'car-view' && !Object.hasOwn(guidePresets, layout.guideMode)) ||
    (layout.assistEnabled !== undefined && typeof layout.assistEnabled !== 'boolean') ||
    (layout.edgeToEdge !== undefined && typeof layout.edgeToEdge !== 'boolean') ||
    (layout.protectCutout !== undefined && typeof layout.protectCutout !== 'boolean') ||
    (layout.extras !== undefined && !Array.isArray(layout.extras))
  ) throw 0
  if (layout.assistPositions !== undefined &&
    (!layout.assistPositions || Array.isArray(layout.assistPositions) ||
      typeof layout.assistPositions !== 'object' ||
      !Object.values(layout.assistPositions).every(pt))) throw 0

  const signals = new Set<Signal>()
  const ids = new Set<string>()
  const unique = (id: string) =>
    typeof id === 'string' && id.length > 0 && !ids.has(id) && ids.add(id)
  for (const w of layout.widgets) {
    if (w.type !== 'assist' || !pt(w.at) || !unique(w.id) || !Array.isArray(w.lamps) || !w.lamps.length) throw 0
    for (const l of w.lamps) {
      if (!Object.hasOwn(labels, l.signal) || signals.has(l.signal) ||
        !color(l.color) || !finite(l.size, 16, 96) || typeof l.idle !== 'boolean' ||
        (l.backgroundOpacity !== undefined && !finite(l.backgroundOpacity, 0, 1)) ||
        (l.showBorder !== undefined && typeof l.showBorder !== 'boolean') ||
        (l.labelScale !== undefined && !finite(l.labelScale, 0.75, 1.5))) throw 0
      signals.add(l.signal)
    }
  }
  if (signals.size !== 2) throw 0
  for (const w of layout.extras ?? []) {
    if (w.type !== 'extra' || !unique(w.id) || !pt(w.at) ||
      typeof w.key !== 'string' || !w.options || Array.isArray(w.options) ||
      typeof w.options !== 'object' ||
      (w.enabled !== undefined && typeof w.enabled !== 'boolean') ||
      (w.locked !== undefined && typeof w.locked !== 'boolean') ||
      (w.scale !== undefined && !finite(w.scale, minWidgetScale, maxWidgetScale)) ||
      (w.frame !== undefined && (!w.frame || !fraction(w.frame.width) || !fraction(w.frame.height))) ||
      (w.opacity !== undefined && !finite(w.opacity, 0.15, 1)) ||
      (w.accent !== undefined && !color(w.accent))) throw 0
    const definition = addons.get(w.key)
    if (definition && !definition.validate(w.options)) throw 0
    if (!validateWidgetOptions(w.key, w.options)) throw 0
    if (isDashboard(w.key) && !validDashboard(w.dashboard!)) throw 0
  }
  return ids
}
