import { expect, test, type Page } from '@playwright/test'

async function openLayouts(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: 'Мобильные устройства' }).click()
  await page.getByRole('button', { name: 'Открыть раскладки' }).click()
}

test('экран телефона поворачивается, сохраняет настройки и не изменяет HUD Windows', async ({ page }) => {
  test.setTimeout(60_000)
  await openLayouts(page)
  const preview = page.locator('.mobile .scene-image')
  await expect(preview).toHaveAttribute('data-reference-width', '960', { timeout: 20000 })
  await page.getByRole('button', { name: 'Повернуть экран' }).click()
  await expect(preview).toHaveAttribute('data-reference-width', '432')
  await page.getByRole('combobox', { name: 'Скорость' }).selectOption('mph')
  await page.getByRole('button', { name: 'Открыть редактор' }).click()
  const canvas = page.locator('.editor-canvas')
  await expect.poll(() => canvas.evaluate(el => el.clientWidth / el.clientHeight)).toBeCloseTo(.45, 2)
  await expect(page.getByRole('button', { name: 'Калибровка' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Добавить виджет' }).click()
  await expect(page.locator('.catalog-card')).toHaveCount(144)
  await page.locator('[data-widget="radar"] button').click()
  const size = page.getByRole('slider', { name: /^Размер/ })
  await size.press('End')
  const maximum = Number(await size.getAttribute('max'))
  expect(maximum).toBeGreaterThan(2)
  expect(Number(await size.inputValue())).toBeCloseTo(maximum, 5)
  await page.getByRole('button', { name: 'Сохранить', exact: true }).click()
  await expect(page.locator('.mobile .scene-image')).toBeVisible({ timeout: 20_000 })
  await openLayouts(page)
  await expect(page.getByRole('combobox', { name: 'Скорость' })).toHaveValue('mph')
  await page.getByRole('button', { name: 'Открыть редактор' }).click()
  await page.locator('.editor-objects').getByRole('button', { name: 'Радар' }).click()
  await expect.poll(async () => Number(await size.inputValue())).toBeCloseTo(maximum, 5)
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Мой HUD' }).click()
  await expect(page.locator('.layout-widgets')).toHaveCount(0)
  expect(await page.evaluate(() => localStorage.getItem('accoverlay.preview'))).toBeNull()
})

test('пресеты добавляют новые раскладки и сохраняют исходную', async ({ page }) => {
  await openLayouts(page)
  const layouts = page.getByRole('combobox', { name: 'Мобильная раскладка' })
  for (const name of ['Приборы', 'Хронометраж', 'Условия', 'Стратегия']) {
    await page.getByRole('button', { name: 'Новая раскладка' }).click()
    await page.getByRole('dialog').getByRole('button', { name, exact: true }).click()
    await expect(layouts.locator('option:checked')).toHaveText(name === 'Приборы' ? 'Приборы (2)' : name)
  }
  await openLayouts(page)
  await expect(layouts.locator('option')).toHaveCount(5)
  await layouts.selectOption('default')
  await expect(layouts.locator('option:checked')).toHaveText('Приборы')
})

test('при конфликте сохраняет черновик как отдельную раскладку', async ({ page, context }) => {
  const other = await context.newPage()
  await openLayouts(page)
  await openLayouts(other)
  await page.getByRole('button', { name: 'Открыть редактор' }).click()
  await page.getByRole('combobox', { name: 'Тема HUD' }).selectOption('classic')
  await other.getByRole('button', { name: 'Новая раскладка' }).click()
  await other.getByRole('button', { name: 'Скопировать с ПК' }).click()
  await expect(page.getByRole('alert')).toContainText('Профиль обновлён')
  await page.getByRole('button', { name: 'Сохранить копию' }).click()
  const layouts = other.getByRole('combobox', { name: 'Мобильная раскладка' })
  await expect(layouts.locator('option')).toHaveCount(3)
  await expect(layouts.locator('option:checked')).toHaveText('Приборы (копия)')
  await other.getByRole('button', { name: 'Открыть редактор' }).click()
  await expect(other.getByRole('combobox', { name: 'Тема HUD' })).toHaveValue('classic')
})

test('крупная приборка помещается в портретный экран без изменения сохранённого размера', async ({ page }) => {
  await openLayouts(page)
  await page.evaluate(async () => {
    const { mobileSaved, saveMobile } = await import(performance.getEntriesByType('resource').findLast(e => new URL(e.name).pathname === '/src/mobile.ts')?.name ?? '/src/mobile.ts')
    const { makeWidget } = await import('/src/widgets/factory.ts')
    const profile = structuredClone(mobileSaved.value.profile)
    profile.layouts.default.extras = [{ ...makeWidget('dash-apex', { x: .5, y: .5 }), scale: 2 }]
    await saveMobile(profile, 0)
  })
  await page.getByRole('button', { name: 'Повернуть экран' }).click()
  const image = page.locator('.mobile img.scene-image[data-reference-width="432"][aria-busy=false]')
  await expect(image).toBeVisible()
  const regions = JSON.parse((await image.getAttribute('data-geometry'))!)
  expect(regions).toHaveLength(1)
  // The bitmap is rounded to physical pixels. A portrait viewport may be 193.5 CSS px wide.
  const bitmap = await image.evaluate((img: HTMLImageElement) => ({
    width: img.naturalWidth, scale: img.getBoundingClientRect().width * devicePixelRatio / 432,
  }))
  expect(regions[0].width * bitmap.scale).toBeCloseTo(bitmap.width, 2)
  await page.getByRole('button', { name: 'Открыть редактор' }).click()
  await expect(page.locator('.hud-item img[aria-busy=false]')).toBeVisible()
  await expect.poll(() => page.locator('.hud-item').evaluate(el =>
    Math.abs(el.clientWidth - el.parentElement!.clientWidth))).toBeLessThanOrEqual(1)
  await expect(page.getByRole('spinbutton', { name: 'Масштаб, %' })).toHaveValue('200')
})

test('сопряжение сверяет код, диагностика и редактор используют размеры телефона', async ({ page }) => {
  await page.goto('/')
  await page.evaluate(async () => {
    const { mobileStatus, mobileProfiles } = await import(performance.getEntriesByType('resource').findLast(e => new URL(e.name).pathname === '/src/mobile.ts')?.name ?? '/src/mobile.ts')
    const device = { id: 'device', name: 'Android', transport: 'bluetooth' }
    const code = '1234ABCD5678'
    mobileProfiles.value = { ...mobileProfiles.value, [device.id]: mobileProfiles.value[''] }
    mobileStatus.value = { ...mobileStatus.value, enabled: true, bluetooth: true, requests: [{ ...device, code }], pending: { ...device, code } }
    // Simulate only the native command response. The UI and preview pipeline are real.
    Object.assign(window, { __TAURI_INTERNALS__: {
      invoke(cmd: string, args: { id: string; code: string; accept: boolean }) {
        if (cmd === 'approve_mobile' && args.id === device.id && args.code === code && args.accept) {
          return { ...mobileStatus.value, requests: [], devices: [device],
            connections: [{ ...device, width: 960, height: 400, hz: 28, bytesPerSecond: 2048 }] }
        }
        if (cmd === 'revoke_mobile' && args.id === device.id)
          return { ...mobileStatus.value, devices: [], connections: [] }
        throw Error('Unexpected request')
      },
    } })
  })
  await page.getByRole('button', { name: /Запрос на подключение/ }).click()
  await expect(page.getByRole('alert')).toContainText('1234ABCD5678')
  await page.getByRole('button', { name: 'Коды совпадают' }).click()
  await page.locator('.mobile').getByRole('button', { name: 'Диагностика' }).click()
  await expect(page.locator('dl')).toContainText('28 Гц')
  await expect(page.locator('dl')).toContainText('2.0 КиБ/с')
  await page.getByRole('button', { name: 'Раскладки', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Повернуть экран' })).toHaveCount(0)
  await page.getByRole('button', { name: 'Открыть редактор' }).click()
  await expect.poll(() => page.locator('.editor-canvas').evaluate(el => el.clientWidth / el.clientHeight)).toBeCloseTo(2.4, 2)
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: 'Мои устройства' }).click()
  await page.getByRole('button', { name: 'Забыть устройство' }).click()
  await page.getByRole('button', { name: 'Отозвать доступ' }).click()
  await expect(page.locator('.device-list li')).toHaveCount(0)
})

test('экран выбирается по привязке, отправка связанной раскладки адресована двум телефонам', async ({page}) => {
  await openLayouts(page)
  await page.evaluate(async () => {
    const { mobileStatus, mobileProfiles } = await import(performance.getEntriesByType('resource').findLast(e => new URL(e.name).pathname === '/src/mobile.ts')?.name ?? '/src/mobile.ts')
    const left = { id: 'left', name: 'Android', transport: 'tcp', width: 960, height: 432, hz: 60, bytesPerSecond: 1024 }
    const right = { ...left, id: 'right', width: 432, height: 960, hz: 25, transport: 'bluetooth' }
    const profiles = { ...mobileProfiles.value }
    for (const device of [left, right]) {
      const current = structuredClone(profiles[''])
      current.profile.layouts.default.name = device.id
      profiles[device.id] = current
    }
    mobileProfiles.value = profiles
    mobileStatus.value = { ...mobileStatus.value, enabled: true, devices: [left, right], connections: [right, left] }
    Object.assign(window, { __TAURI_INTERNALS__: {
      invoke(cmd: string, args: object) {
        if (cmd !== 'distribute_mobile_layout') throw Error('Unexpected request')
        sessionStorage.setItem('test.distribute', JSON.stringify(args))
      },
    } })
  })
  const panel = page.getByRole('combobox', { name: 'Устройство' })
  const title = page.getByRole('combobox', { name: 'Мобильная раскладка' }).locator('option:checked')
  await panel.selectOption('left')
  await expect(title).toHaveText('left')
  await expect(page.locator('.mobile .preview-panel .mono')).toHaveText('960 × 432')
  await panel.selectOption('right')
  await expect(title).toHaveText('right')
  await expect(page.locator('.mobile .preview-panel .mono')).toHaveText('432 × 960')
  await panel.selectOption('')
  await page.getByRole('button', { name: 'Отправить на экраны' }).click()
  const modal = page.getByRole('dialog')
  await modal.getByRole('checkbox', { name: /left/ }).check()
  await modal.getByRole('checkbox', { name: /right/ }).check()
  await modal.getByRole('button', { name: 'Связанный шаблон' }).click()
  await modal.getByRole('button', { name: 'Применить' }).click()
  await expect(modal).not.toBeVisible()
  expect(await page.evaluate(() => JSON.parse(sessionStorage.getItem('test.distribute')!)))
    .toEqual({deviceId: '', revision: 0, linked: true, targets: ['left', 'right']})
})
