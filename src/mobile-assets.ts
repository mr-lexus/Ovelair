import profile from './mobile-default.json'
import { mobilePresets } from './mobile-model'
import english from './locales.en.json'
import { activeGuideLayout, newLayout, setGuidePreset, type View } from './model'
import { acPreview, acWidgets } from './widgets/ac'
import appearance from './widgets/appearance.json'
import { catalog, cockpitPages, panelStyles, widgetByKey, widgetDefaults } from './widgets/catalog'
import { dashboardWidgets } from './widgets/dashboard'
import { demoData, previewData } from './widgets/demo'
import { makeWidget } from './widgets/factory'

// Gallery instances on Android assign fresh widget IDs. Cell IDs are local to each grid.
function template(key: string) {
  if (key === 'assist') return newLayout('').widgets[0]
  const widget = makeWidget(key, { x: .5, y: .5 }, key)
  widget.dashboard?.cells.forEach((cell, index) => { cell.id = 'cell-' + index })
  return widget
}

export function androidAssets() {
  const guides = (['markers', 'grid', 'gates'] as const).map(key => {
    const view: View = { aspect: 1, widgets: [] }
    setGuidePreset(view, key, 1)
    const { aspect, widgets } = activeGuideLayout(view)!
    widgets.forEach((widget, index) => { widget.id = key + '-' + index })
    return { ...widgetByKey.get(key)!, template: { aspect, widgets } }
  })
  const mobile = {
    guides, profile, presets: mobilePresets,
    emptyLayout: { ...newLayout('Новая раскладка'), theme: 'gt90', guideMode: 'off', assistEnabled: false },
    catalog: catalog.filter(entry => !guides.some(guide => guide.key === entry.key)).map(entry => ({
      ...entry, ac: acWidgets.get(entry.key), template: template(entry.key), panelOptions: widgetDefaults(entry.key, true),
    })),
    appearance, english, fields: dashboardWidgets.map(entry => entry.key), pages: cockpitPages, panelStyles,
    demo: previewData(), acDemo: acPreview(previewData()),
  }
  const acc = Array.from({ length: 100 }, (_, i) => demoData(i * 100))
  // Keep the large historical arrays in mobile.json. Only three signals vary each tick.
  const analysis = acc.map(({ sample }) => {
    const race = sample!.race!
    const { closing, delta, lane } = race.analysis!
    delete race.analysis
    return { closing, delta, lane }
  })
  const demo = { acc, ac: acc.map(acPreview), analysis }
  // Keep the checked-in assets stable across JS engines and avoid sub-pixel noise.
  const json = (value: unknown) => JSON.stringify(value, (_, n) =>
    typeof n === 'number' ? Math.round(n * 1e5) / 1e5 : n) + '\n'
  return { 'mobile.json': json(mobile), 'demo.json': json(demo) }
}
