import { describe, expect, it } from 'vitest'
import type { Options } from './addons'
import { brakeCellOptions, catalog, panelStyles, resetAppearance, showTitle, validateWidgetOptions, widgetByKey, widgetDefaults } from './catalog'
import appearance from './appearance.json'
import { cockpitSample, demoData, previewData } from './demo'
import { acPreview, acWidgets } from './ac'
import { addDashboardCell, dashboardWidgets, isDashboard, newDashboard, validDashboard } from './dashboard'
import en from '../locales.en.json'

describe('каталог Ovelair', () => {
  it('сохраняет все поля раскладок и показывает только доступные настройки AC', () => {
    expect([...acWidgets.keys()]).toEqual([...widgetByKey.keys()])
    for (const [key, entry] of acWidgets) {
      expect(entry.description).not.toContain('ACC')
      expect(en).toHaveProperty([entry.title])
      expect(en).toHaveProperty([entry.description])
      for (const setting of entry.settings) {
        expect(en).toHaveProperty([setting.label])
        expect(widgetDefaults(key)[setting.key]).toEqual(setting.default)
        if (setting.type === 'select') for (const choice of setting.choices) {
          expect(en).toHaveProperty([choice.label])
          expect(validateWidgetOptions(key, { [setting.key]: choice.value })).toBe(true)
        }
      }
    }
    expect(acWidgets.get('brake-life')?.settings.map(s => s.key)).toEqual(['part'])
    expect(acWidgets.get('coolant')?.settings).toEqual([])
    expect(widgetByKey.get('coolant')?.settings[0].key).toBe('highC')
  })

  it('меняет только примеры AC и не подменяет реальные данные или примеры ACC', () => {
    const example = cockpitSample()
    const ac = acPreview(example)
    expect(ac.sample?.ac?.peakBrakeC).not.toEqual(ac.sample?.ac?.lapPeakBrakeC)
    expect(ac.sample?.coolantC).toBeNull()
    expect(example.sample?.coolantC).toBeGreaterThan(0)
    expect(example.sample?.ac).toBeUndefined()
    const live = { ...example, phase: 'live' as const }
    expect(acPreview(live)).toBe(live)
    expect(acPreview(ac)).toBe(ac)
  })

  it('проверяет оформление приборов и вложенных полей по общему описанию', () => {
    for (const entry of catalog) {
      for (const key of entry.appearance ?? []) {
        expect(['inner', 'values'].includes(key) || Object.hasOwn(appearance, key), key).toBe(true)
      }
    }
    const panel = newDashboard('dash-custom')
    // Legacy grids must still load and validate each field.
    panel.cells.push({ id: 'legacy', key: 'radar', column: 1, row: 1, width: 1, height: 1, options: {} })
    expect(validDashboard(panel)).toBe(true)
    const radar = panel.cells[0]
    for (const [key, spec] of Object.entries(appearance)) {
      expect(en).toHaveProperty([spec.label])
      const options = { [key]: spec.default }
      expect(validateWidgetOptions('radar', options)).toBe(true)
      for (const invalid of 'min' in spec ? [spec.min - 1, spec.max + 1, Infinity] : [123, 'invalid']) {
        radar.options = { [key]: invalid }
        expect(validateWidgetOptions('radar', radar.options), key).toBe(false)
        expect(validDashboard(panel), key).toBe(false)
      }
    }
  })

  it('сброс вида не меняет диапазон радара, режим скрытия или стиль панели', () => {
    const options = { range: 24, hideQuiet: true, showTitle: true, innerOpacity: 0, backgroundColor: '#aabbcc' }
    expect(showTitle('radar', options)).toBe(true)
    resetAppearance(options)
    expect(options).toEqual({ range: 24, hideQuiet: true })
    expect(showTitle('radar', options)).toBe(false)
    expect(showTitle('rpm', {})).toBe(true)
    expect(showTitle('rpm', { labels: false })).toBe(false)
    const panel = { panelStyle: 'lcd', showBackground: false }
    resetAppearance(panel)
    expect(panel).toEqual({ panelStyle: 'lcd' })
  })
  it('регистрирует 147 уникальных виджетов с валидными настройками', () => {
    expect(catalog).toHaveLength(147)
    expect(widgetByKey.size).toBe(catalog.length)
    for (const entry of catalog) {
      expect(validateWidgetOptions(entry.key, widgetDefaults(entry.key))).toBe(true)
    }
  })

  it('сохраняет параметры таблиц и гоночных приборов в конструкторе', () => {
    const keys = [
      'leaderboard', 'relative', 'battle', 'track-info', 'session-info', 'weather-pro', 'lap-history',
      'race-strategy', 'best-sectors', 'consistency', 'position-change', 'race-pace', 'tyre-monitor',
      'fuel-per-lap', 'stint-time', 'pit-time', 'lap-comparison',
    ]
    for (const key of keys) {
      const panel = newDashboard('dash-custom')
      expect(addDashboardCell(panel, key), key).toBeTruthy()
      const cell = panel.cells[0]
      for (const setting of widgetByKey.get(key)!.settings) {
        cell.options[setting.key] = setting.type === 'boolean' ? !setting.default
          : setting.type === 'number' ? setting.min : setting.choices.at(-1)!.value
      }
      expect(validDashboard(JSON.parse(JSON.stringify(panel))), key).toBe(true)
    }
    expect(validateWidgetOptions('tyre-monitor', { lowPsi: 27, highPsi: 26 })).toBe(false)
    expect(validateWidgetOptions('leaderboard', { scope: 'invalid' })).toBe(false)
    expect(validateWidgetOptions('lap-history', { rows: 0 })).toBe(false)
    expect(validateWidgetOptions('weather-pro', { minutes: 11 })).toBe(false)
  })

  it('показывает в примерах AC и ACC разные порядки по месту и по трассе', () => {
    const frame = demoData(2000)
    for (const data of [frame, acPreview(frame)]) {
      const race = data.sample!.race!
      const player = race.standings.find(d => d.player)!
      const next = race.standings.filter(d => (d.relativeM ?? 0) > 0)
        .sort((a, b) => a.relativeM! - b.relativeM!)[0]
      expect(next.lapDiff).toBe(-1)
      expect(next.position).toBeGreaterThan(player.position!)
      expect(player.lastLapMs).toBe(race.history.at(-1)?.timeMs)
      expect(race.history.some(l => l.valid === false)).toBe(true)
      expect(race.weather.at(-1)?.ageSec).toBe(0)
    }
  })

  it('даёт обоим индикаторам перекрута общий начальный порог и пример падения усилия', () => {
    for (const key of ['understeer', 'steering-force']) {
      const entry = widgetByKey.get(key)!
      expect(entry.category).toBe('Управление')
      expect(entry.description).toContain('усилие')
      expect(dashboardWidgets).toContain(entry)
      expect(en).toHaveProperty([entry.title])
      expect(en).toHaveProperty([entry.description])
      for (const setting of entry.settings) expect(en).toHaveProperty([setting.label])
      expect(widgetDefaults(key).slipStart).toBe(25)
      for (const slipStart of [9, 61, '25']) expect(validateWidgetOptions(key, { slipStart })).toBe(false)
      expect(validateWidgetOptions(key, { dropLimit: 20 })).toBe(true)
    }
    expect(widgetDefaults('understeer').span).toBe(960)
    expect(validateWidgetOptions('understeer', { span: 0 })).toBe(false)
    for (const data of [previewData(), cockpitSample()]) {
      expect(data.sample?.excessSteeringPct).toBe(72)
    }
    expect(demoData(9950).sample?.excessSteeringPct).toBeGreaterThan(80)
    expect(demoData(0).sample?.excessSteeringPct).toBeNull()
  })

  it('предлагает в конструкторе приборы и адаптивные гоночные данные', () => {
    const panel = newDashboard('dash-custom')
    const fields = dashboardWidgets.map(entry => entry.key)
    for (const key of [
      'position', 'intervals', 'radar', 'map', 'session', 'flags', 'mandatory-pits', 'conditions',
      'delta', 'lap-times', 'sector', 'lap', 'progress', 'lap-forecast', 'tyre-sets', 'fuel-plan',
    ]) {
      expect(fields).not.toContain(key)
      expect(addDashboardCell(panel, key)).toBeUndefined()
    }
    expect(panel.cells).toHaveLength(0)
    expect(addDashboardCell(panel, 'fuel')).toBeTruthy()
  })

  it('создаёт 9 приборок, 28 сеток и пустую панель с переводами и без пересечений', () => {
    const panels = catalog.filter(entry => entry.category === 'Панели')
    expect(panels).toHaveLength(38)
    expect(panels.filter(entry => entry.cockpit)).toHaveLength(9)
    for (const { key, title, description, cockpit } of panels) {
      expect(en).toHaveProperty(title)
      expect(en).toHaveProperty([description])
      expect(dashboardWidgets.some(w => w.key === key)).toBe(false)
      if (cockpit) {
        expect(widgetDefaults(key).page).toBe(4)
        expect(isDashboard(key)).toBe(false)
        expect(validateWidgetOptions(key, { page: 3, shiftAt: 96 })).toBe(true)
        expect(validateWidgetOptions(key, { tcBorder: true, absBorder: false })).toBe(true)
        expect(validateWidgetOptions(key, { tcBorderColor: '#41E4FF', absBorderColor: '#f52b83' })).toBe(true)
        expect(validateWidgetOptions(key, { tcBorderColor: '#fff' })).toBe(false)
        expect(validateWidgetOptions(key, { absBorderColor: '#12345z' })).toBe(false)
        for (const assistBorderWidth of [1, 3, 8]) expect(validateWidgetOptions(key, { assistBorderWidth })).toBe(true)
        for (const assistBorderWidth of [0, 9, '3']) expect(validateWidgetOptions(key, { assistBorderWidth })).toBe(false)
        expect(validateWidgetOptions(key, { tcBorder: 'true' })).toBe(false)
        expect(validateWidgetOptions(key, { absBorder: 1 })).toBe(false)
        for (const page of [5, -1, 1.5]) expect(validateWidgetOptions(key, { page })).toBe(false)
        for (const shiftAt of [69, 101]) expect(validateWidgetOptions(key, { shiftAt })).toBe(false)
        continue
      }
      const panel = newDashboard(key)
      expect(validDashboard(panel), key).toBe(true)
      for (const cell of panel.cells) expect(dashboardWidgets, key).toContain(widgetByKey.get(cell.key))
      expect(panel.cells.length === 0, key).toBe(key === 'dash-custom')
    }
  })

  it('разделяет пороги шин у панелей и сохраняет настройки отдельных виджетов', () => {
    const grid = newDashboard('dash-tyres')
    expect(grid.cells.find(c => c.key === 'pressure')?.options).toMatchObject({ lowPsi: 26, highPsi: 27 })
    expect(grid.cells.find(c => c.key === 'tyre-temp')?.options).toMatchObject({ lowC: 70, highC: 100 })
    expect(widgetDefaults('pressure')).toMatchObject({ lowPsi: 0, highPsi: 0 })
    expect(widgetDefaults('tyre-temp')).toMatchObject({ lowC: 0, highC: 0 })
    expect(validateWidgetOptions('dash-apex', { lowPsi: 25.9, highPsi: 0, lowC: 0, highC: 95 })).toBe(true)
    const invalid: Options[] = [{ lowPsi: 27 }, { highPsi: 51 }, { lowC: -1 }, { highC: 181 },
      { lowC: 95, highC: 95 }, { lowPsi: '25' }, { highC: NaN }]
    for (const options of invalid) {
      expect(validateWidgetOptions('dash-apex', options)).toBe(false)
    }
  })

  it('разделяет пороги тормозов по осям и сохраняет старый верхний порог ячейки', () => {
    const defaults = { frontBrakeLowC: 300, frontBrakeHighC: 650, rearBrakeLowC: 250, rearBrakeHighC: 600 }
    for (const key of ['dash-tyres', 'dash-endurance-pro', 'dash-braking', 'dash-battle']) {
      expect(newDashboard(key).cells.find(c => c.key === 'brake-temp')?.options).toMatchObject(defaults)
    }
    expect(brakeCellOptions({ highC: 510, rearBrakeHighC: 490 })).toMatchObject({
      frontBrakeHighC: 510, rearBrakeHighC: 490,
    })
    expect(widgetDefaults('brake-temp')).toEqual({ highC: 0 })
    for (const key of ['dash-apex', 'dash-thermal', 'brake-temp']) {
      expect(validateWidgetOptions(key, { ...defaults, frontBrakeLowC: 0, rearBrakeHighC: 0 })).toBe(true)
      expect(validateWidgetOptions(key, { frontBrakeLowC: 650 })).toBe(false)
      expect(validateWidgetOptions(key, { rearBrakeHighC: 240 })).toBe(false)
      expect(validateWidgetOptions(key, { rearBrakeLowC: -1 })).toBe(false)
      expect(validateWidgetOptions(key, { frontBrakeHighC: 1201 })).toBe(false)
    }
  })

  it('принимает старые панели и проверяет оформление каждого экземпляра', () => {
    expect(widgetDefaults('dash-gt')).not.toHaveProperty('panelStyle')
    expect(validateWidgetOptions('dash-gt', {})).toBe(true)
    expect(validateWidgetOptions('dash-gt', { panelStyle: 'incorrect' })).toBe(false)
    for (const { value } of panelStyles) {
      expect(validateWidgetOptions('dash-custom', { panelStyle: value })).toBe(true)
    }
    const a = widgetDefaults('dash-analog')
    a.panelStyle = 'lcd'
    expect(widgetDefaults('dash-analog').panelStyle).toBe('sport')
    for (const key of ['tach-dial', 'speed-dial', 'shift-lights', 'control-pad', 'lap-forecast', 'intervals']) {
      const entry = widgetByKey.get(key)!
      expect(en).toHaveProperty([entry.title])
      expect(en).toHaveProperty([entry.description])
      expect(validateWidgetOptions(key, widgetDefaults(key))).toBe(true)
    }
  })

  it('включает обе лампы на GT Pro и сохраняет независимость настроек панелей', () => {
    const rpm = (key: string) => newDashboard(key).cells.find(cell => cell.key === 'rpm')!.options
    const first = rpm('dash-gt-pro')
    expect(first.showAssists).toBe(true)
    first.showAssists = false
    expect(rpm('dash-gt-pro').showAssists).toBe(true)
    expect(rpm('dash-gt').showAssists).toBe(false)
    expect(validateWidgetOptions('rpm', { shiftAt: 95 })).toBe(true)
    expect(validateWidgetOptions('rpm', { showAssists: 'true' })).toBe(false)
  })

  it('проверяет значения дополнительных настроек', () => {
    expect(validateWidgetOptions('radar', { range: 20 })).toBe(true)
    expect(validateWidgetOptions('radar', { range: Infinity })).toBe(false)
    expect(validateWidgetOptions('rpm', { shiftAt: 1 })).toBe(false)
    expect(validateWidgetOptions('rpm', { shiftAt: 95 })).toBe(true)
  })

  it('воспроизводит один и тот же пример и меняет телеметрию по времени', () => {
    const first = demoData(1000)
    expect(first).toEqual(demoData(1000))
    expect(first.sample?.speedKmh).not.toBe(demoData(4200).sample?.speedKmh)
    expect(first.trackPath?.points.length).toBeGreaterThan(20)
  })

  it('предпросмотр показывает выбранную подсветку или единственную включённую', () => {
    const both = { tcBorder: true, absBorder: true }
    expect(cockpitSample(both)).toMatchObject({ tcActive: true, absActive: false })
    expect(cockpitSample(both, 'absActive')).toMatchObject({ tcActive: false, absActive: true })
    expect(cockpitSample({ absBorder: true })).toMatchObject({ tcActive: false, absActive: true })
    expect(cockpitSample({ tcBorder: true }, 'absActive')).toMatchObject({ tcActive: true, absActive: false })
  })

  it('в деморежиме TC и ABS срабатывают по отдельности', () => {
    expect([demoData(800).tcActive, demoData(800).absActive]).toEqual([true, false])
    expect([demoData(2200).tcActive, demoData(2200).absActive]).toEqual([false, true])
    expect([demoData(3600).tcActive, demoData(3600).absActive]).toEqual([true, false])
    for (let ms = 0; ms < 4800; ms += 40) {
      const sample = demoData(ms)
      expect(sample.tcActive && sample.absActive).toBe(false)
    }
    expect([demoData(4800).tcActive, demoData(4800).absActive]).toEqual([false, false])
  })
})
