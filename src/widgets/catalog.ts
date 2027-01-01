import entries from './catalog-data.json'
import appearance from './appearance.json'
import type { Options } from './addons'

export const catalogCategories = [
  'Габариты и помощь',
  'Управление',
  'Состояние машины',
  'Темп',
  'Гонка',
  'Топливо и условия',
  'Панели',
] as const

type Category = (typeof catalogCategories)[number]

export type WidgetSetting = { key: string; label: string } & (
  | { type: 'number'; default: number; min: number; max: number; step: number; panelDefault?: number }
  | { type: 'boolean'; default: boolean }
  | { type: 'select'; default: string; choices: readonly { value: string; label: string }[] }
)

type PanelLimit = Omit<Extract<WidgetSetting, { type: 'number' }>, 'default'> & { panelDefault: number }

export const panelStyles = [
  { value: 'theme', label: 'По теме раскладки' },
  { value: 'gt', label: 'GT Digital' },
  { value: 'sport', label: 'Motorsport' },
  { value: 'lcd', label: 'Retro LCD' },
  { value: 'stealth', label: 'Stealth' },
] as const
export type PanelStyle = typeof panelStyles[number]['value']

export type CatalogEntry = {
  analysis?: boolean
  cockpit?: string
  appearance?: readonly string[]
  panelStyle?: PanelStyle
  key: string
  title: string
  category: Category
  description: string
  settings: readonly WidgetSetting[]
  panelSettings?: readonly PanelLimit[]
}

export const catalog = entries as readonly CatalogEntry[]

export const widgetByKey: ReadonlyMap<string, CatalogEntry> = new Map(
  catalog.map((entry) => [entry.key, entry]),
)

export const isCockpit = (key: string) => !!widgetByKey.get(key)?.cockpit

export const tyreRanges = [
  { key: 'pressure', label: 'Давление, psi' },
  { key: 'tyre-temp', label: 'Ядро шины, °C' },
].map(range => ({
  ...range,
  limits: widgetByKey.get(range.key)!.settings.filter(
    (s): s is WidgetSetting & { type: 'number'; panelDefault: number } =>
      s.type === 'number' && s.panelDefault !== undefined,
  ),
}))

const brakes = widgetByKey.get('brake-temp')!.panelSettings!
export const brakeRanges = [
  { key: 'front', label: 'Передние, °C', limits: brakes.slice(0, 2) },
  { key: 'rear', label: 'Задние, °C', limits: brakes.slice(2) },
]
export type PanelRange = { key: string; label: string; limits: readonly PanelLimit[] }

// Earlier grid cells used highC for both axles. In cockpits it is a tyre setting.
export function brakeCellOptions(options: Options): Options {
  const high = options.highC
  if (typeof high !== 'number' || high <= 0) return options
  const defaults: Options = {}
  for (const { limits: [low, upper] } of brakeRanges) {
    defaults[upper.key] = high
    if (high <= low.panelDefault) defaults[low.key] = 0
  }
  return { ...defaults, ...options }
}

export function validPanelRange(range: PanelRange, options: Options) {
  const [low, high] = range.limits.map(s => options[s.key] ?? s.panelDefault)
  return range.limits.every(s => {
    const value = options[s.key] ?? s.panelDefault
    return typeof value === 'number' && value >= s.min && value <= s.max
  }) && (!low || !high || Number(low) < Number(high))
}
// Keep saved IDs 0–3 stable. The overview precedes chassis in the cycle.
export const overviewPage = 4
export const cockpitPages = [
  { id: overviewPage, label: 'Обзор' },
  { id: 0, label: 'Шасси' },
  { id: 1, label: 'Тормоза' },
  { id: 2, label: 'Шины' },
  { id: 3, label: 'Топливо' },
] as const
export const nextPage = (page: number, step: number) => (page + step + cockpitPages.length) % cockpitPages.length

export function showTitle(key: string, options: Options) {
  return typeof options.showTitle === 'boolean' ? options.showTitle : key !== 'radar' && options.labels !== false
}

export function resetAppearance(options: Options) {
  for (const key of Object.keys(appearance)) delete options[key]
}

function validAppearance(options: Options) {
  return Object.entries(appearance).every(([name, setting]) => {
    const v = options[name]
    if (v === undefined) return true
    if ('min' in setting) return typeof v === 'number' && Number.isFinite(v) && v >= setting.min && v <= setting.max
    return typeof setting.default === 'boolean' ? typeof v === 'boolean' : typeof v === 'string' && /^#[\da-f]{6}$/i.test(v)
  })
}

export function widgetDefaults(key: string, inPanel = false): Options {
  const entry = widgetByKey.get(key)
  if (inPanel && entry?.panelSettings) {
    return Object.fromEntries(entry.panelSettings.map(s => [s.key, s.panelDefault]))
  }
  const options = Object.fromEntries((entry?.settings ?? []).map(s =>
    [s.key, inPanel && s.type === 'number' ? s.panelDefault ?? s.default : s.default]))
  if (entry?.panelStyle) options.panelStyle = entry.panelStyle
  if (entry?.cockpit) options.page = overviewPage
  return options
}

export function validateWidgetOptions(key: string, options: Options): boolean {
  if (widgetByKey.has(key) && !validAppearance(options)) return false
  if (isCockpit(key)) {
    const { page = overviewPage, shiftAt = 96, tcBorder = false, absBorder = false } = options
    return typeof page === 'number' && Number.isInteger(page) && page >= 0 && page < cockpitPages.length &&
      tyreRanges.every(range => validPanelRange(range, options)) &&
      brakeRanges.every(range => validPanelRange(range, options)) &&
      typeof tcBorder === 'boolean' && typeof absBorder === 'boolean' &&
      typeof shiftAt === 'number' && Number.isInteger(shiftAt) && shiftAt >= 70 && shiftAt <= 100
  }
  if (key === 'brake-temp' && !brakeRanges.every(range => validPanelRange(range, brakeCellOptions(options)))) return false
  if (key === 'tyre-monitor' && !tyreRanges.every(range => validPanelRange(range, options))) return false
  if (key.startsWith('dash-') && options.panelStyle !== undefined &&
      !panelStyles.some(style => style.value === options.panelStyle)) return false
  return (widgetByKey.get(key)?.settings ?? []).every((setting) => {
    const value = options[setting.key]
    if (value === undefined) return true
    if (setting.type === 'boolean') return typeof value === 'boolean'
    if (setting.type === 'select') return setting.choices.some((choice) => choice.value === value)
    return typeof value === 'number' && Number.isFinite(value) && value >= setting.min && value <= setting.max
  })
}
