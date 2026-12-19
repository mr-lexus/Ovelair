import { vt } from './i18n'
import { displayWidgets } from './bridge'
import { newLayout, type Extra, type GuidePreset, type Layout, type Point } from './model'
import { widgetByKey, widgetDefaults } from './widgets/catalog'
import { isDashboard, newDashboard } from './widgets/dashboard'
import { addons, createAddon } from './widgets/addons'

export function widgetTitle(key: string) {
  return vt(displayWidgets.value.get(key)?.title ?? addons.get(key)?.title) || key
}

export function makeWidget(key: string, at: Point, id: string = crypto.randomUUID()): Extra {
  if (addons.has(key) && !widgetByKey.has(key)) return { ...createAddon(key), at, id }
  return {
    type: 'extra', id, key, at, options: widgetDefaults(key),
    ...(isDashboard(key) ? { dashboard: newDashboard(key) } : {}),
  }
}

export function addWidget(layout: Layout, key: string): string {
  if (key === 'assist') {
    layout.assistEnabled = true
    return layout.widgets[0].id
  }
  if (key === 'grid' || key === 'gates' || key === 'markers') {
    layout.guideMode = key
    return ''
  }
  const occupied = [
    ...(layout.extras ?? []).filter((widget) => widget.enabled !== false),
    ...layout.widgets,
  ]
  const slots = [0.85, 0.14, 0.68, 0.32].flatMap((y) =>
    [0.2, 0.8, 0.5].map((x) => ({ x, y })),
  )
  const at = slots.find((slot) => occupied.every((widget) =>
    Math.abs(slot.x - widget.at.x) > 0.12 || Math.abs(slot.y - widget.at.y) > 0.12))
  const widget = makeWidget(key, key === 'understeer' || !at ? { x: 0.5, y: 0.5 } : at)
  layout.extras = [...(layout.extras ?? []), widget]
  return widget.id
}

type Preset = {
  name: string
  guide: GuidePreset
  assists: boolean
  widgets: readonly (readonly [string, number, number])[]
}

export const layoutPresets = {
  dimensions: {
    name: 'Габариты', guide: 'gates', assists: true,
    widgets: [['speed', 0.42, 0.86], ['gear', 0.6, 0.86]],
  },
  qualifying: {
    name: 'Квалификация', guide: 'off', assists: false,
    widgets: [['delta', 0.5, 0.15], ['lap-times', 0.18, 0.15], ['pressure', 0.8, 0.8],
      ['inputs', 0.22, 0.8], ['flags', 0.82, 0.15]],
  },
  race: {
    name: 'Гонка', guide: 'off', assists: false,
    widgets: [['position', 0.16, 0.15], ['fuel-estimate', 0.8, 0.83], ['session', 0.52, 0.15],
      ['flags', 0.84, 0.15], ['radar', 0.18, 0.78], ['pit-limiter', 0.5, 0.84]],
  },
} as const satisfies Record<string, Preset>

export function presetLayout(preset: Preset): Layout {
  return {
    ...newLayout(vt(preset.name)),
    theme: 'gt90',
    guideMode: preset.guide,
    assistEnabled: preset.assists,
    extras: preset.widgets.map(([key, x, y]) => makeWidget(key, { x, y })),
  }
}
