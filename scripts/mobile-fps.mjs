// Open a running HUD, then: node scripts/mobile-fps.mjs (adb honors ANDROID_SERIAL).
// Replay saved dumps: node scripts/mobile-fps.mjs target/mobile/p1 target/mobile/p2
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { setTimeout as sleep } from 'node:timers/promises'

const pkg = 'dev.accoverlay.mobile'
const activity = pkg + '/' + pkg + '.MainActivity'
const valid = t => t > 0 && t < 9e18 // Exclude pending fences (INT64_MAX).
const adb = (...args) => execFileSync('adb', ['shell', 'dumpsys', ...args], {
  encoding: 'utf8', timeout: 5000, windowsHide: true,
})

function layerStats(...args) {
  try { return adb('SurfaceFlinger', ...args) }
  catch { return '' } // Some devices do not expose layer stats to adb.
}

function collect(gfx, sf, app, presented) {
  let fields, main = true
  for (const line of gfx.split(/\r?\n/)) {
    if (line.startsWith('Window:')) main = line.includes(activity)
    if (line.startsWith('Flags,')) fields = line.split(',')
    if (!main || !fields || !line.startsWith('0,')) continue
    const values = line.split(',').map(Number)
    const get = name => values[fields.indexOf(name)]
    const start = get('IntendedVsync'), end = get('FrameCompleted')
    if (!valid(start) || !valid(end) || end < start) continue
    const input = get('HandleInputStart'), draw = get('DrawStart'), sync = get('SyncQueued')
    const dequeue = get('DequeueBufferDuration')
    app.set(start, {
      end,
      startMs: input >= start && input <= end ? (input - start) / 1e6 : null,
      drawMs: draw >= start && sync >= draw && sync <= end ? (sync - draw) / 1e6 : null,
      dequeueMs: dequeue >= 0 && dequeue <= end - start ? dequeue / 1e6 : null,
      totalMs: (end - start) / 1e6,
    })
  }
  for (const line of sf.split(/\r?\n/)) {
    const columns = line.trim().split(/\s+/).map(Number)
    if (columns.length === 3 && valid(columns[1])) presented.add(columns[1])
  }
}

function report(name, frames, interval) {
  if (frames.length < 2) return console.log(name + ' · недостаточно временных меток')
  const fps = interval ? frames.length * 1e9 / interval
    : (frames.length - 1) * 1e9 / (frames.at(-1) - frames[0])
  const times = frames.slice(1).map((t, i) => (t - frames[i]) / 1e6).sort((a, b) => a - b)
  const gaps = times.filter(ms => ms > 25).length
  const median = times[Math.floor(times.length / 2)]
  console.log(`${name} · ${fps.toFixed(2)} FPS, кадров ${frames.length}, медиана ${median.toFixed(2)} мс, интервалов >25 мс ${gaps}`)
}

async function measure(prefix) {
  const app = new Map(), presented = new Set()
  let from, to
  if (prefix) {
    for (let i = 0; existsSync(`${prefix}-gfx-${i}.txt`); i++) {
      const sf = `${prefix}-sf-${i}.txt`
      collect(readFileSync(`${prefix}-gfx-${i}.txt`, 'utf8'), existsSync(sf) ? readFileSync(sf, 'utf8') : '', app, presented)
    }
  } else {
    const layer = layerStats('--list').split(/\r?\n/).find(s => s.startsWith(activity) && !s.includes("'"))
    const gfx = () => adb('gfxinfo', pkg, 'framestats')
    const uptime = dump => Number(/Uptime:\s*(\d+)/.exec(dump)?.[1]) * 1e6
    from = uptime(gfx())
    if (!valid(from)) throw Error('Нет Uptime в gfxinfo. Проверьте, что HUD открыт.')
    do {
      await sleep(600)
      const sample = gfx()
      to = uptime(sample)
      if (!(to > from)) throw Error('Недоступно время устройства.')
      collect(sample, layer ? layerStats('--latency', "'" + layer + "'") : '', app, presented)
    } while (to - from < 15e9)
  }
  const frames = [...app.keys()].sort((a, b) => a - b).filter(t => prefix || (t > from && app.get(t).end <= to))
  if (frames.length < 2) throw Error('Недостаточно завершённых кадров MainActivity. Откройте активный HUD.')
  const begin = from ?? frames[0], end = to ?? app.get(frames.at(-1)).end
  const shown = [...presented].filter(t => t >= begin && t <= end).sort((a, b) => a - b)
  console.log(`${prefix || pkg} · ${((end - begin) / 1e9).toFixed(2)} с`)
  // Saved runs include the first slice. Live runs exclude the device's old ring buffer.
  const interval = prefix ? undefined : end - begin
  report('Приложение', frames, interval)
  report('SurfaceFlinger', shown, interval)
  for (const [field, label] of [
    ['startMs', 'IntendedVsync → HandleInputStart'],
    ['drawMs', 'DrawStart → SyncQueued'],
    ['dequeueMs', 'DequeueBufferDuration'],
    ['totalMs', 'IntendedVsync → FrameCompleted'],
  ]) {
    const values = frames.map(t => app.get(t)[field]).filter(t => t !== null).sort((a, b) => a - b)
    const p95 = values[Math.ceil(values.length * .95) - 1]
    console.log(label + ' p95 ·', p95 === undefined ? 'нет данных' : p95.toFixed(3) + ' мс')
  }
}

try {
  const prefixes = process.argv.slice(2)
  for (const prefix of prefixes.length ? prefixes : [null]) await measure(prefix)
} catch (error) {
  console.error(error.message)
  process.exitCode = 1
}
