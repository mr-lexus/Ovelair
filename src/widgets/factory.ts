import type { Extra, Point } from '../model'
import { addons, createAddon } from './addons'
import { widgetByKey, widgetDefaults } from './catalog'
import { isDashboard, newDashboard } from './dashboard'

export function makeWidget(key: string, at: Point, id: string = crypto.randomUUID()): Extra {
  if (addons.has(key) && !widgetByKey.has(key)) return { ...createAddon(key), at, id }
  return {
    type: 'extra', id, key, at, options: widgetDefaults(key),
    ...(isDashboard(key) ? { dashboard: newDashboard(key) } : {}),
  }
}
