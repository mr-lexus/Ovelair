import { describe, expect, it } from 'vitest'
import { defaults } from './model'
import { androidAssets } from './mobile-assets'
import { activeMobile, editorConfig, firstMobileProfile, mobilePresets, mobileProfile, mobileScreen, withLayout } from './mobile-model'
import { catalog } from './widgets/catalog'
import { validDashboard } from './widgets/dashboard'
import mobile from '../android/app/src/main/assets/mobile.json?raw'
import demo from '../android/app/src/main/assets/demo.json?raw'

describe('мобильный HUD', () => {
  it('добавляет мобильные пресеты копиями, сохраняя исходные пользовательские раскладки', () => {
    const profile = firstMobileProfile()
    profile.layouts.default.name = 'Моя панель'
    expect(mobilePresets.map(preset => preset.name)).toEqual(['Приборы', 'Хронометраж', 'Условия', 'Стратегия'])
    for (const preset of mobilePresets) {
      const added = withLayout(profile, preset, preset.name)
      const next = added.layouts[added.activeLayoutId]
      expect(Object.keys(added.layouts)).toHaveLength(2)
      expect(added.layouts.default.name).toBe('Моя панель')
      expect(next.extras!.length).toBeGreaterThan(0)
      expect(next.extras).not.toBe(preset.extras)
      expect(next).toEqual(preset)
      expect(() => editorConfig(added)).not.toThrow()
    }
    expect(Object.keys(profile.layouts)).toEqual(['default'])
  })

  it('копирует приборы отдельно от калибровки и настроек Windows', () => {
    const desktop = defaults()
    desktop.layouts.default.guideMode = 'gates'
    const copy = withLayout(firstMobileProfile(), desktop.layouts.default, 'Копия')
    const active = copy.layouts[copy.activeLayoutId]
    active.widgets[0].at.x = .18
    expect(desktop.layouts.default.widgets[0].at.x).toBe(.5)
    expect(desktop.layouts.default.guideMode).toBe('gates')
    expect(active.guideMode).toBe('off')
    const config = editorConfig(copy)
    config.shortcut = 'F1'
    config.hudEnabled = false
    expect(mobileProfile(config)).toEqual(copy)
    active.guideMode = 'grid'
    expect(() => editorConfig(copy)).toThrow()
  })

  it('использует рабочую область устройства и допускает редактор без подключения', () => {
    const device = { id: 'phone', name: 'Android', transport: 'tcp' as const, width: 410, height: 960, hz: 60, bytesPerSecond: 1000 }
    expect(mobileScreen(device, false)).toEqual({ width: 410, height: 960 })
    expect(mobileScreen(null, false)).toEqual({ width: 960, height: 432 })
    expect(mobileScreen(null, true)).toEqual({ width: 432, height: 960 })
  })

  it('выбирает размеры, отступы и текущие страницы по привязке, даже когда модели совпадают', () => {
    const left = { id: 'one', name: 'Android', transport: 'tcp' as const, width: 960, height: 432, safe: [40, 0, 0, 0], hz: 60, bytesPerSecond: 900 }
    const right = { ...left, id: 'two', transport: 'bluetooth' as const, width: 410, height: 960, safe: [0, 22, 0, 0] }
    const status = { enabled: true, port: 39831, endpoints: [], bluetooth: true, warning: '', devices: [left, right],
      requests: [], connections: [right, left], pages: { one: { offset: 0, offsets: { rpm: 3 } }, two: { offset: 2, offsets: {} } } }
    const first = activeMobile(status, left.id)
    expect(mobileScreen(first.connected, true)).toEqual({ width: 960, height: 432, safe: left.safe })
    expect(first.offsets.rpm).toBe(3)
    expect(activeMobile(status, right.id).pageOffset).toBe(2)
    const offline = activeMobile({ ...status, connections: [right] }, left.id)
    expect(offline.connected).toBeNull()
    expect(offline.offsets.rpm).toBe(3)
    expect(activeMobile(status, '').connected).toBeNull()
  })

  it('синхронизирует Android с каталогом, переводами и демоданными обеих игр', () => {
    const assets = androidAssets()
    expect(assets['mobile.json'].trim() === mobile.trim(), 'Запустите pnpm mobile:assets').toBe(true)
    expect(assets['demo.json'].trim() === demo.trim(), 'Запустите pnpm mobile:assets').toBe(true)
    const series = JSON.parse(demo)
    expect(series.analysis).toHaveLength(series.acc.length)
    expect(series.analysis).toHaveLength(series.ac.length)
    for (const key of ['closing', 'delta', 'lane'])
      expect(series.analysis[0][key]).not.toEqual(series.analysis[8][key])
    expect(series.analysis[0].line).toBeUndefined()
    const data = JSON.parse(mobile)
    expect(data.profile).toEqual(firstMobileProfile())
    expect(data.presets).toEqual(mobilePresets)
    expect(data.guides.map((e: { key: string }) => e.key)).toEqual(['markers', 'grid', 'gates'])
    for (const guide of data.guides) expect(guide.template.widgets).toHaveLength(2)
    expect(data.catalog.map((e: { key: string }) => e.key))
      .toEqual(catalog.map(e => e.key).filter(key => !['markers', 'grid', 'gates'].includes(key)))
    for (const entry of data.catalog) {
      expect(entry.ac.key).toBe(entry.key)
      expect(entry.template.type).toBe(entry.key === 'assist' ? 'assist' : 'extra')
      if (entry.template.dashboard) expect(validDashboard(entry.template.dashboard)).toBe(true)
      if (entry.key !== 'assist') {
        const profile = firstMobileProfile()
        profile.layouts.default.extras = [entry.template]
        expect(() => editorConfig(profile), entry.key).not.toThrow()
      }
    }
    const frames = JSON.parse(demo)
    expect(frames.acc).toHaveLength(100)
    expect(frames.ac).toHaveLength(100)
    expect(frames.acc[0].sample.ac).toBeUndefined()
    expect(frames.ac[0].sample.ac.compound).toBeTruthy()
  })
})
