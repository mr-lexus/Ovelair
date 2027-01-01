import type { Options } from './addons'
import { isCockpit, validateWidgetOptions, widgetByKey, widgetDefaults } from './catalog'

export type DashboardCell = {
  id: string
  key: string
  column: number
  row: number
  width: number
  height: number
  options: Options
}
export type Dashboard = { columns: number; cells: DashboardCell[] }

export const dashboardRows = 6
export const isDashboard = (key: string) => key.startsWith('dash-') && widgetByKey.has(key) && !isCockpit(key)
// Keep saved grids readable even when a field is now only offered as a standalone widget.
const savedFields = [...widgetByKey.values()].filter(({ category }) =>
  category !== 'Габариты и помощь' && category !== 'Панели',
)
const widgetKeys = new Set(savedFields.map(({ key }) => key))
const raceFields = new Set([
  'leaderboard', 'relative', 'battle', 'track-info', 'session-info', 'weather-pro', 'lap-history',
  'race-strategy', 'best-sectors', 'consistency', 'position-change', 'race-pace', 'fuel-per-lap',
  'stint-time', 'pit-time', 'lap-comparison',
])
export const dashboardWidgets = savedFields.filter(({ key, category }) =>
  category === 'Управление' || (category === 'Состояние машины' && key !== 'tyre-sets') ||
  widgetByKey.get(key)?.analysis || raceFields.has(key) || ['fuel', 'fuel-estimate', 'pit-limiter'].includes(key),
)
type Slot = [key: string, column: number, row: number, width?: number, height?: number, options?: Options]
const noTitle = { showTitle: false }
const assistLights = { ...noTitle, showAssists: true }
const pedalBars = { ...noTitle, direction: 'horizontal' }
const gtFields: Slot[] = [
  ['gear', 2, 2, 1, 1, noTitle], ['speed', 1, 2, 1, 1, noTitle], ['electronics', 3, 2, 1, 1, noTitle],
]
const templates: Record<string, { columns: number; slots: Slot[] }> = {
  'dash-duel-pro': { columns: 3, slots: [
    ['battle', 1, 1, 3, 1, noTitle], ['relative', 1, 2, 3, 1, { ...noTitle, rows: 5 }],
  ] },
  'dash-qualifying-pro': { columns: 4, slots: [
    ['lap-history', 1, 1, 4, 1, noTitle], ['best-sectors', 1, 2, 4, 1, noTitle],
    ['race-pace', 1, 3, 2, 1, { showDelta: false }], ['lap-comparison', 3, 3, 2],
  ] },
  'dash-strategy': { columns: 4, slots: [
    ['race-strategy', 1, 1, 4, 1, noTitle], ['session-info', 1, 2, 4, 1, { ...noTitle, view: 'strip', showBest: false }],
    ['stint-time', 1, 3, 2], ['pit-time', 3, 3, 2],
  ] },
  'dash-conditions': { columns: 4, slots: [
    ['weather-pro', 1, 1, 2, 1, noTitle], ['tyre-monitor', 3, 1, 2, 1, noTitle],
    ['track-info', 1, 2, 4, 1, { ...noTitle, view: 'strip' }],
  ] },
  'dash-race-pro': { columns: 4, slots: [
    ['session-info', 1, 1, 3, 1, { ...noTitle, view: 'strip', showBest: false, showSession: false }],
    ['position-change', 4, 1], ['leaderboard', 1, 2, 4, 1, { ...noTitle, scope: 'top', rows: 5 }],
  ] },
  'dash-gt-elite': { columns: 4, slots: [
    ['rpm', 1, 1, 4, 1, assistLights], ['speed', 1, 2, 1, 2, noTitle],
    ['gear', 2, 2, 2, 2, noTitle], ['electronics', 4, 2, 1, 2, noTitle],
  ] },
  'dash-analog': { columns: 3, slots: [
    ['tach-dial', 1, 1, 1, 2, noTitle], ['gear', 2, 1, 1, 1, noTitle],
    ['fuel', 2, 2, 1, 1, noTitle], ['speed-dial', 3, 1, 1, 2, noTitle],
  ] },
  'dash-formula': { columns: 4, slots: [
    ['shift-lights', 1, 1, 4, 1, noTitle], ['speed', 1, 2, 1, 1, noTitle],
    ['gear', 2, 2, 2, 2, noTitle], ['fuel', 1, 3], ['pedals', 4, 2, 1, 2, noTitle],
  ] },
  'dash-lcd': { columns: 3, slots: [
    ['rpm', 1, 1, 3, 1, noTitle], ['speed', 1, 2, 1, 1, noTitle],
    ['gear', 2, 2, 1, 1, noTitle], ['fuel', 3, 2, 1, 1, noTitle],
  ] },
  'dash-minimal': { columns: 4, slots: [
    ['speed', 1, 1, 1, 1, noTitle], ['gear', 2, 1, 1, 1, noTitle], ['rpm', 3, 1, 2, 1, noTitle],
  ] },
  'dash-endurance-pro': { columns: 4, slots: [
    ['fuel', 1, 1], ['fuel-estimate', 2, 1, 2], ['coolant', 4, 1],
    ['pressure', 1, 2], ['tyre-temp', 2, 2], ['brake-temp', 3, 2], ['brake-life', 4, 2],
  ] },
  'dash-trainer': { columns: 4, slots: [
    ['control-pad', 1, 1, 2, 2, noTitle], ['inputs', 3, 1, 2, 1, { ...noTitle, assists: true }],
    ['rpm', 3, 2, 2, 1, assistLights],
  ] },
  'dash-control': { columns: 4, slots: [
    ['rpm', 1, 1, 4, 1, assistLights],
    ['electronics', 1, 2, 2], ['pedals', 3, 2, 2, 1, pedalBars],
    ['damage', 1, 3, 2, 1, { hideQuiet: false }], ['coolant', 3, 3], ['fuel', 4, 3],
  ] },
  'dash-gt-pro': { columns: 3, slots: [['rpm', 1, 1, 3, 1, assistLights], ...gtFields] },
  'dash-sprint': { columns: 4, slots: [
    ['speed', 1, 1, 1, 1, noTitle], ['gear', 2, 1, 1, 1, noTitle], ['rpm', 3, 1, 2, 1, assistLights],
  ] },
  'dash-tower': { columns: 2, slots: [
    ['rpm', 1, 1, 2, 1, assistLights], ['gear', 1, 2, 1, 2, noTitle],
    ['speed', 2, 2, 1, 1, noTitle], ['fuel', 2, 3], ['pedals', 1, 4, 2, 1, pedalBars],
  ] },
  'dash-qualifying': { columns: 4, slots: [
    ['shift-lights', 1, 1, 4, 1, noTitle], ['steering', 1, 2, 2],
    ['pedals', 3, 2, 2, 1, pedalBars], ['wheel-slip', 1, 3, 2], ['pressure', 3, 3, 2],
  ] },
  'dash-braking': { columns: 4, slots: [
    ['rpm', 1, 1, 2, 1, assistLights], ['pedals', 3, 1, 2, 1, pedalBars],
    ['inputs', 1, 2, 2], ['brake-temp', 3, 2], ['brake-life', 4, 2],
  ] },
  'dash-battle': { columns: 3, slots: [
    ['brake-temp', 1, 1], ['brake-life', 2, 1], ['brake-life', 3, 1, 1, 1, { part: 'discs' }],
    ['pedals', 1, 2], ['inputs', 2, 2, 2, 1, { assists: true }],
  ] },
  'dash-endurance': { columns: 3, slots: [
    ['fuel', 1, 1], ['fuel-estimate', 2, 1, 2],
    ['coolant', 1, 2], ['damage', 2, 2, 2, 1, { hideQuiet: false }],
  ] },
  'dash-grip': { columns: 3, slots: [
    ['pressure', 1, 1], ['tyre-temp', 2, 1], ['wheel-slip', 3, 1],
    ['steering', 1, 2, 2], ['suspension', 3, 2],
  ] },
  'dash-pit': { columns: 4, slots: [
    ['speed', 1, 1], ['pit-limiter', 2, 1, 2, 1, { hideQuiet: false }], ['fuel', 4, 1],
    ['pressure', 1, 2], ['brake-life', 2, 2], ['damage', 3, 2, 2, 1, { hideQuiet: false }],
  ] },
  'dash-track': { columns: 4, slots: [
    ['control-pad', 1, 1, 2, 2, noTitle], ['suspension', 3, 1, 2], ['wheel-slip', 3, 2, 2],
  ] },
  'dash-gt': { columns: 3, slots: [['rpm', 1, 1, 3, 1, noTitle], ...gtFields] },
  'dash-compact': { columns: 4, slots: [['speed', 1, 1, 1, 1, noTitle], ['gear', 2, 1, 1, 1, noTitle], ['rpm', 3, 1, 2, 1, noTitle]] },
  'dash-practice': { columns: 3, slots: [['inputs', 1, 1, 2], ['steering-force', 3, 1], ['pedals', 1, 2], ['steering', 2, 2, 2]] },
  'dash-tyres': { columns: 3, slots: [['pressure', 1, 1], ['tyre-temp', 2, 1], ['brake-temp', 3, 1]] },
  'dash-race': { columns: 3, slots: [
    ['speed', 1, 1, 1, 1, noTitle], ['gear', 2, 1, 1, 1, noTitle], ['fuel', 3, 1],
    ['coolant', 1, 2], ['electronics', 2, 2, 2],
  ] },
  'dash-custom': { columns: 3, slots: [] },
}

function makeCell(...[key, column, row, width = 1, height = 1, options]: Slot): DashboardCell {
  return { id: crypto.randomUUID(), key, column, row, width, height, options: { ...widgetDefaults(key, true), ...options } }
}

export function templateTitle(panelKey: string, fieldKey: string) {
  return templates[panelKey]?.slots.find(([key]) => key === fieldKey)?.[5]?.showTitle
}

export function newDashboard(key: string): Dashboard {
  const { columns, slots } = templates[key]
  return { columns, cells: slots.map(slot => makeCell(...slot)) }
}

function integer(value: number, min: number, max: number) {
  return Number.isInteger(value) && value >= min && value <= max
}

export function fits(dashboard: Dashboard, cell: DashboardCell) {
  if (!integer(cell.column, 1, dashboard.columns) || !integer(cell.width, 1, dashboard.columns) ||
      !integer(cell.row, 1, dashboardRows) || !integer(cell.height, 1, dashboardRows) ||
      cell.column + cell.width - 1 > dashboard.columns || cell.row + cell.height - 1 > dashboardRows) return false
  return dashboard.cells.every((other) => other.id === cell.id ||
    cell.column + cell.width <= other.column || other.column + other.width <= cell.column ||
    cell.row + cell.height <= other.row || other.row + other.height <= cell.row)
}

export function addDashboardCell(dashboard: Dashboard, key: string) {
  if (!dashboardWidgets.some(entry => entry.key === key)) return
  const cell = makeCell(key, 1, 1)
  for (let row = 1; row <= dashboardRows; row++) {
    for (let column = 1; column <= dashboard.columns; column++) {
      Object.assign(cell, { column, row })
      if (fits(dashboard, cell)) {
        dashboard.cells.push(cell)
        return cell.id
      }
    }
  }
}

export function validDashboard(value: Dashboard) {
  if (!value || !integer(value.columns, 1, 4) || !Array.isArray(value.cells) ||
      value.cells.length > value.columns * dashboardRows) return false
  const ids = new Set<string>()
  return value.cells.every((cell) => {
    if (!cell || typeof cell.id !== 'string' || !cell.id || ids.has(cell.id) || !widgetKeys.has(cell.key) ||
        !cell.options || Array.isArray(cell.options) || typeof cell.options !== 'object' ||
        !Object.values(cell.options).every((item) => ['string', 'number', 'boolean'].includes(typeof item)) ||
        !validateWidgetOptions(cell.key, cell.options)) return false
    ids.add(cell.id)
    return fits(value, cell)
  })
}
