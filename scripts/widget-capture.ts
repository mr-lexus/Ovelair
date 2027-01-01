import { createApp, h, nextTick, ref, shallowRef } from 'vue'
import { setLocale, vt, type Locale } from '../src/i18n'
import WidgetPreview from '../src/WidgetPreview.vue'
import { makeWidget } from '../src/layout-presets'
import { catalog, cockpitPages, isCockpit } from '../src/widgets/catalog'
import { acPreview, acWidgets } from '../src/widgets/ac'
import { addDashboardCell } from '../src/widgets/dashboard'
import { demoData } from '../src/widgets/demo'
import { defaultUnits } from '../src/widgets/telemetry-types'
import '../src/style.css'
import '../src/workspace.css'
import '../src/console.css'

const key = ref('')
let originalAc = false
const widget = shallowRef<ReturnType<typeof makeWidget>>()
const telemetry = shallowRef(demoData())
const nudge = ref(0)
createApp({
  render: () => key.value ? h(WidgetPreview, {
    class: 'expanded-preview capture-tile', key: key.value,
    widgetKey: key.value, sampleWidget: widget.value, guideNudge: nudge.value,
    scale: window.innerWidth >= 1080 ? 2 : 1, units: defaultUnits, data: telemetry.value, theme: 'gt90',
  }) : null,
}).mount('#capture')

function entries(lang: Locale) {
  setLocale(lang)
  return catalog.map(({ key, title, description, category }) => {
    const ac = acWidgets.get(key)!
    return {
      key, title: vt(title), description: vt(description), category, categoryName: vt(category),
      cockpit: isCockpit(key), acTitle: vt(ac.title), acDescription: vt(ac.description),
      acClip: isCockpit(key) || ['dash-gt', 'dash-gt-elite', 'dash-gt-pro',
        'coolant', 'brake-life', 'tyre-sets', 'electronics', 'conditions', 'weather-pro', 'dash-conditions',
        'leaderboard', 'relative', 'battle', 'dash-duel-pro', 'dash-race-pro', 'race-strategy', 'dash-strategy',
        'dash-endurance-pro', 'dash-control', 'dash-braking', 'dash-battle',
        'dash-endurance', 'dash-pit', 'dash-race'].includes(key),
    }
  })
}

async function open(id: string, lang: Locale, ac: boolean) {
  setLocale(lang)
  originalAc = ac
  key.value = id
  widget.value = makeWidget(id, { x: .5, y: .5 })
  if (id === 'understeer') widget.value.options.span = 420
  await nextTick()
}

async function draw(ms: number) {
  const elapsed = (ms + 2100) / 1000
  const wave = (1 + Math.sin(elapsed * 1.2)) / 2
  const step = ms >= 1900
  const frame = demoData(ms + 2100)
  const sample = frame.sample!
  const race = sample.race!
  if (widget.value && isCockpit(key.value)) {
    const page = cockpitPages[Math.floor(ms / 1200)].id
    widget.value = { ...widget.value, options: { ...widget.value.options, page } }
  }
  switch (key.value) {
    case 'steering-force':
    case 'understeer':
      sample.excessSteeringPct = Math.round(47 + 38 * Math.cos(ms * Math.PI / 1000))
      break
    case 'coolant':
      sample.coolantC = 85 + wave * 4
      sample.airTempC = step ? 27 : 26
      break
    case 'tyre-monitor':
    case 'pressure':
      sample.pressurePsi = [26.2 + wave * .6, 26.4 + wave * .6, 26.1 + wave * .5, 26.3 + wave * .4]
      break
    case 'tyre-temp':
      sample.tyreTempC = [84 + wave * 3, 86 + wave * 2, 83 + wave * 3, 85 + wave * 2]
      break
    case 'brake-life':
      sample.padMm = step ? [24.9, 25.1, 26, 26.1] : [25, 25.2, 26, 26.1]
      break
    case 'tyre-sets':
      sample.strategyTyreSet = step ? 4 : 3
      break
    case 'electronics':
      sample.tcLevel = step ? 5 : 4
      sample.tcCut = step ? 3 : 2
      break
    case 'damage':
      sample.damage = step ? [0, 2, 0, 0, 0] : [0, 0, 0, 1, 0]
      break
    case 'sector':
      sample.sector = step ? 3 : 2
      sample.sectorMs = step ? 31_832 : 32_731
      break
    case 'lap':
      sample.lap = step ? 8 : 7
      sample.validLap = !step
      break
    case 'position':
      sample.position = step ? 4 : 5
      break
    case 'mandatory-pits':
      sample.mandatoryPits = step ? 0 : 1
      break
    case 'pit-limiter':
      sample.inPitLane = true
      sample.pitLimiter = !step
      break
    case 'dash-pit':
      sample.inPitLane = true
      sample.speedKmh = Math.max(59, 85 - ms / 55)
      sample.pitLimiter = ms >= 1200
      sample.strategyTyreSet = step ? 4 : 3
      break
    case 'fuel':
    case 'fuel-estimate':
    case 'fuel-plan':
      sample.fuelLiters = 24.8 - ms / 5900
      sample.fuelLaps = 8.8 - ms / 6200
      break
    case 'pit-time':
      race.pitMs = 28_317 + Math.round(ms)
      break
    case 'position-change':
      race.positionChange = step ? 4 : 3
      break
    case 'dash-qualifying-pro':
    case 'lap-history':
    case 'consistency':
    case 'best-sectors':
    case 'race-pace':
    case 'fuel-per-lap':
    case 'lap-comparison':
      if (step) {
        sample.lastLapMs = 106_921
        sample.fuelPerLap = 2.81
        race.consistencyMs = 562
        race.bestSectorsMs = [36_215, 32_641, 37_591]
        race.history = [...race.history, {
          lap: 7, timeMs: sample.lastLapMs, sectorsMs: [36_215, 32_775, 37_931],
          valid: true, position: 5, fuelLiters: 2.67,
        }]
      }
      break
    case 'dash-conditions':
    case 'weather-pro':
    case 'conditions':
      sample.roadTempC = step ? 33 : 34
      sample.rain = step ? 'Слабый дождь' : 'Сухо'
      break
  }
  if (key.value === 'dash-custom' && widget.value?.dashboard) {
    const panel = widget.value
    const dashboard = { ...panel.dashboard!, cells: [...panel.dashboard!.cells] }
    if (ms >= 950 && dashboard.cells.length === 0) addDashboardCell(dashboard, 'gear')
    if (ms >= 1800 && dashboard.cells.length === 1) addDashboardCell(dashboard, 'speed')
    if (ms >= 2750 && dashboard.cells.length === 2) addDashboardCell(dashboard, 'rpm')
    widget.value = { ...panel, dashboard }
  }
  nudge.value = (wave - .5) * .15
  const data = originalAc ? acPreview(frame) : frame
  const ac = data.sample?.ac
  if (ac) {
    // The original AC module has no car numbers or mandatory pit stop count.
    race.standings.forEach(driver => { driver.number = null })
    data.sample!.mandatoryPits = null
  }
  if (ac && step) {
    ac.stintLap = 5
    ac.peakBrakeC = [712, 742, 560, 565]
    ac.engineBrake = 3
    ac.windMs = 3.1
  }
  telemetry.value = data
  await nextTick()
  const deadline = performance.now() + 10000
  while (true) {
    const error = document.querySelector('.snapshot-error')
    if (error) throw Error(error.textContent || 'Preview failed')
    const image = document.querySelector<HTMLImageElement>('.capture-tile img[aria-busy="false"]')
    if (image) { await image.decode(); return }
    if (performance.now() > deadline) throw Error('Timed out waiting for Rust preview')
    await new Promise(requestAnimationFrame)
  }
}

Object.assign(window, { ovelairCapture: { entries, open, draw } })
