import { chromium } from '@playwright/test'
import { once } from 'node:events'
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { fileURLToPath } from 'node:url'
import { spawn, execFileSync } from 'node:child_process'

const origin = process.env.OVE_DEMO_URL || 'http://127.0.0.1:1433'
const ffmpeg = process.env.OVE_FFMPEG || 'ffmpeg'
const media = new URL('../docs/media/', import.meta.url)
const out = (file) => fileURLToPath(new URL(file, media))
const languages = ['en', 'ru']
const fps = 15
const accepted = process.argv.slice(2).filter((arg) => !arg.startsWith('--'))
const frames = fps * 4
const heroOnly = process.argv.includes('--hero-only')
const skipHero = process.argv.includes('--clips-only')
execFileSync(ffmpeg, ['-hide_banner', '-version'], { stdio: 'ignore', windowsHide: true })

const browser = await chromium.launch({ channel: 'chrome' })
await mkdir(new URL('widgets/', media), { recursive: true })
await mkdir(new URL('../test-results/', import.meta.url), { recursive: true })

async function mobilePreview(locale) {
  const { profile, demo } = JSON.parse(await readFile(new URL('../android/app/src/main/assets/mobile.json', import.meta.url), 'utf8'))
  const { timing } = JSON.parse(await readFile(new URL('../src/mobile-presets.json', import.meta.url), 'utf8'))
  const scene = { widgets: timing.extras, locale, mobile: true, theme: profile.layouts.default.theme, units: profile.units }
  const response = await fetch(new URL('/__hud_preview', origin), {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ scene, data: demo, width: 1280, height: 720, scale: 1280 / 960 }),
  })
  if (!response.ok) throw Error(await response.text())
  const { png } = await response.json()
  await writeFile(out(locale + '-mobile.png'), Buffer.from(png, 'base64'))
}

async function screenshotHero(lang) {
  const dashboard = await browser.newPage({ locale: lang, viewport: { width: 1120, height: 750 } })
  try {
    await dashboard.goto(origin)
    await dashboard.evaluate(async (locale) => {
      const { defaults } = await import('/src/model.ts')
      const { presetLayout, layoutPresets, makeWidget } = await import('/src/layout-presets.ts')
      const { setLocale } = await import('/src/i18n.ts')
      setLocale(locale)
      const config = defaults()
      config.locale = locale
      const layout = presetLayout(layoutPresets.race)
      layout.extras = [
        makeWidget('dash-apex', { x: .5, y: .76 }),
        makeWidget('radar', { x: .86, y: .16 }),
        makeWidget('map', { x: .12, y: .13 }),
        makeWidget('fuel-plan', { x: .9, y: .86 }),
      ]
      config.layouts.default = layout
      localStorage.setItem('accoverlay.preview', JSON.stringify({ revision: 1, config }))
    }, lang)
    await dashboard.reload()
    const image = dashboard.locator('.viewport img[aria-busy="false"]')
    await image.waitFor()
    await image.evaluate(el => el.decode())
    await dashboard.screenshot({ path: out(lang + '-workspace.jpg'), type: 'jpeg', quality: 88 })
  } finally {
    await dashboard.close()
  }
}

async function fixture(hero = false) {
  const [width, height] = hero ? [1080, 544] : [400, 232]
  const page = await browser.newPage({ viewport: { width, height } })
  await page.goto(new URL('/scripts/widget-capture.html', origin).href)
  await page.addStyleTag({ content: `
    .capture-tile { width: ${width}px; height: ${height}px; }
    html,body { overflow: hidden; }
    ${hero ? '.capture-tile { background: #101318 !important; border: 0 !important; }' : ''}
  ` })
  await page.waitForFunction(() => window.ovelairCapture !== undefined)
  return page
}

async function renderClip(page, lang, key, ac, hero = false) {
  const stem = (hero ? '' : 'widgets/') + lang + (ac ? '-ac-' : '-') + key
  await page.evaluate(async ({ lang, key, ac }) => {
    const capture = window.ovelairCapture
    await capture.open(key, lang, ac)
    await capture.draw(0)
  }, { lang, key, ac })
  await page.locator('.capture-tile').waitFor()
  const poster = await page.screenshot({ type: 'jpeg', quality: 89 })
  // Keep the published demo intact if a reload interrupts the capture.
  const pending = fileURLToPath(new URL('../test-results/' + stem.replace('/', '-') + '.mp4', import.meta.url))

  const encoder = spawn(ffmpeg, [
    '-hide_banner', '-loglevel', 'error', '-y', '-f', 'image2pipe', '-framerate', String(fps),
    '-c:v', 'mjpeg', '-i', 'pipe:0', '-an', '-c:v', 'libx264', '-crf', '22',
    '-threads', '1', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', pending,
  ], { stdio: ['pipe', 'ignore', 'pipe'], windowsHide: true })
  let errors = ''
  encoder.stderr.on('data', (chunk) => { errors += chunk })
  const closed = once(encoder, 'close')
  encoder.stdin.on('error', () => {}) // The exit code below includes the encoder's error.
  try {
    for (let i = 0; i < frames && !encoder.stdin.destroyed; i++) {
      await page.evaluate((ms) => window.ovelairCapture.draw(ms), i * 1000 / fps)
      const frame = await page.screenshot({ type: 'jpeg', quality: 92 })
      if (!encoder.stdin.destroyed)
        await new Promise((done) => encoder.stdin.write(frame, done))
    }
  } finally {
    encoder.stdin.end()
    const [code] = await closed
    if (code !== 0) throw Error(stem + ' encoder failed: ' + errors)
  }
  await rename(pending, out(stem + '.mp4'))
  await writeFile(out(stem + '.jpg'), poster)
}

try {
  if (!skipHero) await Promise.all(languages.map(async lang => {
    await screenshotHero(lang)
    await mobilePreview(lang)
    const page = await fixture(true)
    try {
      for (const key of ['dash-apex', 'dash-orbit', 'dash-strada']) {
        await renderClip(page, lang, key, false, true)
        await renderClip(page, lang, key, true, true)
        console.log(lang, 'hero', key)
      }
    } finally {
      await page.close()
    }
  }))
  if (!heroOnly) {
    const page = await fixture()
    const entries = await page.evaluate((languages) => {
      const { entries } = window.ovelairCapture
      return Object.fromEntries(languages.map((lang) => [lang, entries(lang)]))
    }, languages)
    await page.close()
    await writeFile(new URL('../test-results/site-catalog.json', import.meta.url), JSON.stringify(entries), 'utf8')
    const jobs = languages.flatMap((lang) =>
      entries[lang].filter(({ key }) => accepted.length === 0 || accepted.includes(key))
        .flatMap(({ key, acClip }) => acClip ? [{ lang, key }, { lang, key, ac: true }] : [{ lang, key }]),
    )
    if (jobs.length === 0) throw Error('No matching widgets: ' + accepted.join(', '))
    await Promise.all(Array.from({ length: Math.min(5, jobs.length) }, async () => {
      const page = await fixture()
      try {
        for (let job = jobs.shift(); job; job = jobs.shift()) {
          await renderClip(page, job.lang, job.key, job.ac)
          console.log(job.lang, job.ac ? 'ac' : 'acc', job.key)
        }
      } finally {
        await page.close()
      }
    }))
  }
} finally {
  await browser.close()
}
