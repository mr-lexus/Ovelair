import { chromium, expect } from '@playwright/test'
import { spawn, execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import { rm } from 'node:fs/promises'
import { createServer } from 'node:net'
import { tmpdir } from 'node:os'
import { resolve, join, relative, basename, dirname } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
const exe = resolve(
  process.argv.slice(2).find((a) => !a.startsWith('--')) ||
    'src-tauri/target/release/acc-overlay.exe',
)
const existing = execFileSync(
  'powershell.exe',
  [
    '-NoProfile',
    '-Command',
    "(Get-Process -Name 'acc-overlay' -ErrorAction SilentlyContinue | Measure-Object).Count",
  ],
  { encoding: 'utf8', windowsHide: true },
).trim()
if (existing !== '0')
  throw Error('Закройте ACCOverlay перед изолированным тестом.')
const live = process.argv.includes('--with-game')
const base = mkdtempSync(join(tmpdir(), 'accoverlay-smoke-'))
const profileDir = join(base, 'config')
const legacyProfile = JSON.stringify({
  version: 1, shortcut: 'Ctrl+Shift+F10', cars: {},
  widgets: [{
    type: 'assist', id: 'legacy-assists', at: { x: 0.42, y: 0.75 },
    lamps: [
      { signal: 'tcActive', color: '#c7f464', size: 32, idle: false },
      { signal: 'absActive', color: '#ffb761', size: 35, idle: false },
    ],
  }],
}, null, 2) + '\n'
mkdirSync(profileDir)
writeFileSync(join(profileDir, 'profiles.json'), legacyProfile)
const baseEnv = {
  ...process.env,
  ACCOVERLAY_CONFIG_DIR: profileDir,
}
let child, browser, env
let launchCount = 0
const messages = []
async function launch(args = []) {
  // A WebView2 child can outlive its host. Isolate the CDP target on each restart,
  // keeping the Rust profile directory so persistence is still tested.
  const probe = createServer()
  await new Promise((resolve) => probe.listen(0, '127.0.0.1', resolve))
  const port = probe.address().port
  await new Promise((resolve) => probe.close(resolve))
  env = {
    ...baseEnv,
    WEBVIEW2_USER_DATA_FOLDER: join(base, 'webview-' + ++launchCount),
    WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
      '--remote-debugging-port=' + port + ' --remote-debugging-address=127.0.0.1',
  }
  child = spawn(exe, args, { env, windowsHide: true, stdio: 'ignore' })
  let ready = false
  for (let i = 0; i < 140; i++) {
    if (child.exitCode !== null)
      throw Error('Application exited: ' + child.exitCode)
    try {
      ready = (await fetch('http://127.0.0.1:' + port + '/json/version')).ok
    } catch {}
    if (ready) break
    await sleep(250)
  }
  if (!ready) throw Error('WebView2 debugging endpoint did not start')
  browser = await chromium.connectOverCDP('http://127.0.0.1:' + port)
  const context = browser.contexts()[0]
  let main, hud
  for (let i = 0; i < 80; i++) {
    main = context
      .pages()
      .find(
        (p) =>
          p.url().includes('tauri.localhost') &&
          !p.url().includes('window=overlay'),
      )
    hud = context.pages().find((p) => p.url().includes('window=overlay'))
    if (main && hud) break
    await sleep(250)
  }
  if (!main || !hud)
    throw Error('Targets: ' + context.pages().map((p) => p.url()))
  main.on('pageerror', (e) => messages.push(e.message))
  hud.on('pageerror', (e) => messages.push(e.message))
  return { main, hud }
}
async function activateExistingInstance() {
  const second = spawn(exe, [], { env, windowsHide: true, stdio: 'ignore' })
  try {
    const code = await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => reject(Error('Second instance did not exit')), 8000)
      second.once('exit', (code) => { clearTimeout(timeout); resolve(code) })
      second.once('error', (error) => { clearTimeout(timeout); reject(error) })
    })
    expect(code).toBe(0)
  } finally {
    if (second.exitCode === null) second.kill()
  }
}
async function stop() {
  if (browser) {
    await browser.close().catch(() => {})
    browser = null
  }
  if (child && child.exitCode === null) {
    child.kill()
    await Promise.race([new Promise((r) => child.once('exit', r)), sleep(2500)])
  }
}
function win(op) {
  return JSON.parse(
    execFileSync('python', ['tests/window_state.py', String(child.pid), op], {
      encoding: 'utf8', windowsHide: true,
    }),
  )
}
try {
  let { main, hud } = await launch()
  await expect(main.getByRole('switch', { name: 'Деморежим' })).toBeEnabled({ timeout: 15000 })
  await sleep(1700)
  const initialConnection = await main.locator('.connection').innerText()
  console.log(
    'Simulator:',
    initialConnection,
    await main.locator('.car-name').innerText(),
  )
  const preview = main.locator('.preview-panel img[aria-busy="false"]')
  await expect(preview).toHaveAttribute('data-geometry', /legacy-assists/)
  expect(readFileSync(join(profileDir, 'profiles.json'), 'utf8')).toBe(legacyProfile)
  const idle = win('driving')
  console.log('Driving window:', idle)
  if (!idle.transparent || !idle.noactivate)
    throw Error('Idle window accepts input')
  const visibility = main.getByRole('switch', { name: 'Показывать HUD' })
  await visibility.click()
  await expect(visibility).not.toBeChecked()
  await visibility.click()
  await expect(visibility).toBeChecked()
  expect(readFileSync(join(profileDir, 'profiles.v1.json'), 'utf8')).toBe(legacyProfile)
  if (live) {
    expect(initialConnection).toBe('На трассе')
    await expect(main.getByRole('button', { name: 'Редактировать поверх игры' })).toBeEnabled()
    await main
      .getByRole('button', { name: 'Редактировать поверх игры' })
      .click()
    await expect(hud.locator('.toolbox')).toBeVisible()
    await expect.poll(() => win('inspect').visible).toBe(true)
    const target = win('game')
    console.log('Simulator client vs HUD', target)
    expect(target.rect).toEqual(target.game)
    win('game-minimize')
    try {
      await expect.poll(() => win('game').gameMinimized).toBe(true)
      await expect.poll(() => win('inspect').visible).toBe(false)
      await expect(hud.locator('.toolbox')).toHaveCount(1)
    } finally {
      win('game-restore')
    }
    await expect.poll(() => win('game').gameMinimized).toBe(false)
    await hud.keyboard.press('Escape')
    await expect(hud.locator('.toolbox')).toHaveCount(0)
    console.log('Minimizing the simulator hides the editor and keeps its draft')
  }
  await activateExistingInstance()
  await main.getByRole('switch', { name: 'Деморежим' }).click()
  await expect(main.locator('.connection')).toContainText('Деморежим')
  // WebView2 accepts CDP clicks even when the native window is in the background.
  // The editor deliberately hides on loss of Windows focus.
  await main.bringToFront()
  win('focus-main')
  await expect.poll(() => win('inspect').mainForeground).toBe(true)
  await main.getByRole('button', { name: 'Редактировать поверх игры' }).click()
  await expect(hud.getByText('Редактор оверлея', { exact: true })).toBeVisible()
  await expect.poll(() => win('inspect').visible).toBe(true)
  await expect.poll(() => win('inspect').hudForeground).toBe(true)
  expect(win('driving').visible).toBe(false)
  const edit = win('inspect')
  console.log('Editor window:', edit)
  if (!edit.visible || edit.transparent || edit.noactivate)
    throw Error('Editor is not interactive')
  await hud.getByRole('button', { name: 'Начать калибровку' }).click()
  await hud.getByRole('button', { name: 'Разделить', exact: true }).click()
  await hud.getByRole('button', { name: '+ Точка', exact: true }).click()
  await hud.getByRole('button', { name: 'Сохранить', exact: true }).click()
  await main.getByText('TC/ABS и ориентиры', { exact: true }).click()
  await expect(
    main.getByRole('combobox', { name: 'Индикация TC и ABS' }),
  ).toHaveValue('split')
  await expect(hud.locator('.toolbox')).toHaveCount(0)
  await main.getByRole('button', { name: 'Редактировать поверх игры' }).click()
  await expect(hud.locator('.toolbox')).toBeVisible()
  win('close')
  await expect(hud.locator('.toolbox')).toHaveCount(0)
  await main.getByRole('button', { name: 'Редактировать поверх игры' }).click()
  await expect(hud.locator('.toolbox')).toBeVisible()
  await hud.keyboard.press('Escape')
  await expect(hud.locator('.toolbox')).toHaveCount(0)
  await main.getByRole('button', { name: 'Панели', exact: true }).click()
  await main.locator('[data-widget="dash-analog"] .gallery-actions').getByRole('button', { name: 'В конструктор' }).click()
  await expect(main.locator('.builder-preview img[aria-busy=false]')).toBeVisible({ timeout: 15000 })
  await main.getByLabel('Оформление панели').selectOption('lcd')
  await main.getByRole('button', { name: 'Сохранить', exact: true }).click()
  await expect(main.locator('.panel-gallery')).toBeVisible()
  const saved = JSON.parse(
    readFileSync(join(base, 'config', 'profiles.json'), 'utf8'),
  )
  expect(saved.version).toBe(2)
  expect(saved.layouts.default.extras.find(w => w.key === 'dash-analog').options.panelStyle).toBe('lcd')
  expect(saved.layouts.default.widgets[0].id).toBe('legacy-assists')
  expect(saved.layouts.default.assistPositions.combined).toEqual({ x: 0.42, y: 0.75 })
  if (saved.cars.demo_gt3.views['Кокпит'].widgets.length !== 3)
    throw Error('Calibration missing')
  await stop()
  await sleep(700)
  ;({ main, hud } = await launch(['--tray']))
  expect(win('inspect').mainVisible).toBe(false)
  await activateExistingInstance()
  await expect.poll(() => win('inspect').mainVisible).toBe(true)
  await expect(main.getByRole('button', { name: 'Analog Sport', exact: true })).toBeVisible()
  await main.getByText('TC/ABS и ориентиры', { exact: true }).click()
  try {
    await expect(
      main.getByRole('combobox', { name: 'Индикация TC и ABS' }),
    ).toHaveValue('split', { timeout: 15000 })
  } catch (e) {
    console.error('Restored window status:', await main.locator('.error, .connection').allTextContents())
    console.error('Restored overlay status:', await hud.locator('.error').allTextContents())
    console.error('IPC profile:', await main.evaluate(async () => {
      try {
        const profile = await Promise.race([
          window.__TAURI_INTERNALS__.invoke('get_config'),
          new Promise((_, reject) => setTimeout(() => reject(Error('IPC timeout')), 3000)),
        ])
        return { revision: profile.revision, version: profile.config?.version }
      } catch (e) {
        return String(e)
      }
    }))
    throw e
  }
  await main.getByRole('switch', { name: 'Деморежим' }).click()
  await expect.poll(async () => {
    const geometry = await main.locator('.preview-panel img[aria-busy="false"]').getAttribute('data-geometry')
    return JSON.parse(geometry).filter(r => r.kind === 'guide' && !r.end).length
  }).toBe(1)
  if (live && initialConnection === 'На трассе') {
    await main.getByRole('switch', { name: 'Деморежим' }).click()
    await expect(main.locator('.connection')).toHaveText('На трассе')
    await main.getByRole('button', { name: 'Виджеты', exact: true }).click()
    await main.getByRole('button', { name: 'Скорость', exact: true }).click()
    const detail = main.getByRole('dialog')
    await detail.getByRole('button', { name: 'Добавить в HUD' }).click()
    await expect(detail.getByRole('status')).toHaveText('Добавлено в раскладку')
    await detail.getByRole('button', { name: 'Закрыть пример' }).click()
    await main.getByRole('button', { name: 'Мой HUD', exact: true }).click()
    await main.getByRole('button', { name: 'Редактировать поверх игры' }).click()
    await expect(hud.locator('.toolbox')).toBeVisible()
    await hud.keyboard.press('Escape')
    await expect.poll(() => win('driving').visible).toBe(true)
    const driving = win('driving')
    const gameInput = win('game-input')
    expect(driving.rect).toEqual(gameInput.game)
    expect(gameInput.inputToGame).toBe(true)
    expect(driving.transparent && driving.noactivate).toBe(true)
    await activateExistingInstance()
  }
  await main.getByRole('button', { name: 'Настройки', exact: true }).click()
  const autostart = main.getByRole('switch', { name: 'Запускать при входе в Windows' })
  await expect(autostart).toBeEnabled()
  if ((await autostart.getAttribute('aria-checked')) === 'false') {
    try {
      await autostart.click()
      await expect(autostart).toBeChecked()
    } finally {
      if ((await autostart.getAttribute('aria-checked')) === 'true') await autostart.click()
    }
    await expect(autostart).not.toBeChecked()
  }
  const version = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version
  await main.getByRole('button', { name: 'Обновления', exact: true }).click()
  const updates = main.locator('.update-panel')
  await expect(updates.locator('h2')).toContainText('v' + version)
  await expect(updates.getByRole('combobox')).toHaveValue(version.includes('-') ? 'beta' : 'stable')
  if (process.argv.includes('--published')) {
    const check = updates.getByRole('button', { name: 'Проверить обновления' })
    await check.click({ timeout: 65000 })
    await expect(updates.getByRole('status')).toHaveText('Новых версий нет.', { timeout: 65000 })
    await main.getByRole('button', { name: 'Приложения', exact: true }).click()
    const discover = main.locator('.discover iframe')
    await expect(discover).toHaveAttribute('sandbox', '')
    await expect(discover.contentFrame().locator('h1')).toHaveText('SimGym', { timeout: 20000 })
    console.log('PASS: public update channel and SimGym in WebView2')
  }
  await main.getByRole('button', { name: 'Виджеты', exact: true }).click()
  await main.locator('[data-widget="fuel-margin"] .catalog-preview-button').click()
  await main.getByRole('dialog').getByRole('button', { name: 'Справка' }).click()
  const help = main.locator('.handbook')
  await expect(help.getByRole('heading', { name: 'Баланс топлива' })).toBeVisible()
  await help.getByRole('searchbox').fill('дистанции')
  await help.getByRole('button', { name: 'Дельта по дистанции' }).click()
  await expect(help.getByRole('heading', { name: 'Дельта по дистанции' })).toBeVisible()
  console.log('PASS: packaged version, default update channel and widget help')
  await main.getByRole('button', { name: 'Развернуть', exact: true }).click()
  await expect.poll(() => win('inspect').mainMaximized).toBe(true)
  await main.getByRole('button', { name: 'Восстановить', exact: true }).click()
  await expect.poll(() => win('inspect').mainMaximized).toBe(false)
  await main.getByRole('button', { name: 'Свернуть', exact: true }).click()
  await expect.poll(() => win('inspect').mainMinimized).toBe(true)
  await activateExistingInstance()
  await expect.poll(() => win('inspect').mainMinimized).toBe(false)
  await main.getByRole('button', { name: 'Закрыть в трей', exact: true }).click()
  await expect.poll(() => win('inspect').mainVisible).toBe(false)
  if (messages.length) throw Error(messages.join('\n'))
  console.log(
    'PASS: Windows application, native input modes, v1 backup/migration, v2 save/restart, tray startup, single instance, close-to-tray and Escape',
  )
} finally {
  await stop()
  const folder = realpathSync(base),
    root = realpathSync(tmpdir())
  if (
    dirname(folder) === root &&
    /^accoverlay-smoke-[a-z0-9]+$/i.test(basename(folder)) &&
    !relative(root, folder).includes('..')
  ) {
    await rm(folder, {
      recursive: true,
      force: true,
      maxRetries: 8,
      retryDelay: 250,
    })
  }
}
