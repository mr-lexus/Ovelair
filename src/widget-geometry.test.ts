import { describe, expect, it } from 'vitest'
import { activeLayout, defaults, move, parseConfig, type Extra } from './model'
import { fit, place, proportions, scaleLimit, setDimension, setScale, snapLines, transform, usableArea, widgetBox } from './widget-geometry'

const area = { width: 960, height: 432 }
const metrics = { area, base: { width: 194, height: 90 } }
const extra = (): Extra => ({ type: 'extra', id: 'rpm', key: 'rpm', options: {}, at: { x: .5, y: .5 } })

describe('геометрия виджета', () => {
  it('проверяет масштаб, размеры, блокировку и отступы для мобильных и обычных профилей', () => {
    const config = defaults()
    const layout = activeLayout(config)
    const w = extra()
    layout.extras = [w]
    expect(parseConfig(config)).toEqual(config)
    layout.edgeToEdge = true
    layout.protectCutout = false
    w.locked = false
    w.frame = { width: 1, height: .001 }
    for (const scale of [.05, 2, 64]) {
      w.scale = scale
      expect(parseConfig(config)).toEqual(config)
    }
    for (const invalid of [{ scale: .049 }, { scale: 64.01 }, { scale: NaN }, { frame: null },
      { frame: { width: 1 } }, { frame: { width: 1.01, height: 1 } }, { frame: { width: 1, height: 0 } },
      { frame: { width: '0.5', height: .5 } }, { locked: 'true' }]) {
      const bad = structuredClone(config)
      Object.assign(activeLayout(bad).extras![0], invalid)
      expect(() => parseConfig(bad)).toThrow()
    }
    for (const invalid of [{ edgeToEdge: 1 }, { protectCutout: null }]) {
      const bad = structuredClone(config)
      Object.assign(activeLayout(bad), invalid)
      expect(() => parseConfig(bad)).toThrow()
    }
  })

  it('учитывает вырезы с обеих сторон и в портретной ориентации', () => {
    expect(usableArea(area)).toEqual({ x: 0, y: 0, ...area })
    expect(usableArea(area, [41, 0, 0, 0])).toEqual({ x: 41, y: 0, width: 919, height: 432 })
    expect(usableArea(area, [0, 0, 31, 0])).toEqual({ x: 0, y: 0, width: 929, height: 432 })
    expect(usableArea(area, [41, 0, 0, 0], true)).toEqual({ x: 0, y: 0, ...area })
    expect(usableArea({ width: 432, height: 960 }, [0, 22, 0, 13])).toEqual({ x: 0, y: 22, width: 432, height: 925 })
    const w = extra()
    w.at.x = 1
    w.frame = { width: .01, height: .01 }
    expect(widgetBox(w, { ...metrics, safe: [0, 0, 48, 0] }).x).toBeCloseTo(907.2)
    expect(widgetBox(w, metrics).x).toBeCloseTo(950.4)
  })

  it('при повороте ограничивает только видимый размер и сохраняет исходный масштаб', () => {
    const w = extra()
    expect(scaleLimit(metrics)).toBeCloseTo(4.8)
    expect(scaleLimit({ area, base: { width: 1, height: 1 } })).toBe(64)
    setScale(w, 4)
    expect(widgetBox(w, metrics)).toEqual({ x: 92, y: 36, width: 776, height: 360 })
    expect(widgetBox(w, { area: { width: 432, height: 960 }, base: metrics.base }).width).toBeCloseTo(432)
    expect(w.scale).toBe(4)
    setScale(w, 1)
    fit(w, metrics, 'width')
    expect(widgetBox(w, metrics)).toEqual({ x: 0, y: 171, width: 960, height: 90 })
    fit(w, metrics, 'height')
    expect(widgetBox(w, metrics)).toEqual({ x: 0, y: 0, ...area })
    proportions(w, metrics, true)
    expect(w).not.toHaveProperty('frame')
    expect(w.scale).toBeCloseTo(4.8)
  })

  it('одинаково обрабатывает точный ввод, перетаскивание края и изменение размера за угол', () => {
    const w = extra()
    const entered = extra()
    const lines = snapLines(area, [])
    for (const item of [w, entered]) place(item, metrics, { x: 12, y: 25 })
    transform(w, metrics, widgetBox(w, metrics), { x: 194, y: 90 }, 'se', lines, -1)
    setDimension(entered, metrics, 'width', 388)
    expect(w).toEqual(entered)
    for (const item of [w, entered]) proportions(item, metrics, false)
    transform(w, metrics, widgetBox(w, metrics), { x: 212, y: 70 }, 'e', lines, -1)
    setDimension(entered, metrics, 'width', 600)
    expect(w).toEqual(entered)
    const start = widgetBox(w, metrics)
    transform(w, metrics, start, { x: -30, y: 50 }, 'nw', lines, -1)
    const result = widgetBox(w, metrics)
    expect(result.x).toBeCloseTo(0)
    expect(result.x + result.width).toBeCloseTo(start.x + start.width)
    expect(result.y + result.height).toBeCloseTo(start.y + start.height)
  })

  it('привязывается к краю, соседу и центру, позволяет выйти из привязки', () => {
    const w = extra()
    const start = widgetBox(w, metrics)
    const lines = snapLines(area, [{ x: 300, y: 0, width: 80, height: 50 }])
    const drag = (x: number, y: number) => transform(w, metrics, start, { x: x - start.x, y: y - start.y }, 'body', lines, 5)
    expect(drag(2, 47)).toEqual({ x: 0, y: 50 })
    expect(drag(4, 170)).toEqual({ x: 0, y: 216 })
    drag(6, 170)
    expect(widgetBox(w, metrics).x).toBeCloseTo(6)
    expect(drag(108, 341)).toEqual({ x: 300, y: 432 })
  })

  it('блокировка исключает перетаскивание, ввод размера и сдвиг с клавиатуры', () => {
    const w = extra()
    w.locked = true
    const original = structuredClone(w)
    move(w, { x: .2, y: .2 })
    fit(w, metrics, 'screen')
    setDimension(w, metrics, 'x', 1)
    proportions(w, metrics, false)
    setScale(w, 2)
    transform(w, metrics, widgetBox(w, metrics), { x: 40, y: 50 }, 'sw', snapLines(area, []), 5)
    expect(w).toEqual(original)
  })
})
