import { expect, test, type Page } from '@playwright/test'

async function prepare(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: 'Настройки', exact: true }).click()
  await page.evaluate(async () => {
    const { persist, config } = await import('/src/bridge.ts')
    const { makeWidget } = await import('/src/widgets/factory.ts')
    const draft = JSON.parse(JSON.stringify(config.value))
    const left = makeWidget('dash-apex', { x: .1, y: .5 }, 'left')
    left.options.page = 2
    const right = makeWidget('dash-apex', { x: .9, y: .5 }, 'right')
    right.options.page = 4
    draft.layouts.default.extras = [left, right]
    await persist(draft)
  })
}

async function press(page: Page, key: string) {
  await page.locator('#route-binding').click()
  await page.keyboard.press(key)
}

test('переназначение и синхронизация двух одинаковых приборок', async ({ page }) => {
  await prepare(page)
  const add = page.getByRole('button', { name: /Назначить кнопку/ })
  const save = page.getByRole('button', { name: 'Сохранить настройки' })
  const choose = page.getByRole('checkbox', { name: /Apex GT/ })
  await add.click()
  await press(page, 'Control+Shift+F10')
  await expect(page.getByRole('alert')).toContainText('системной')
  await expect(save).toBeDisabled()
  await press(page, 'F7')
  await choose.nth(1).check()
  await page.getByRole('button', { name: 'Применить' }).click()
  await add.click()
  await press(page, 'F7')
  await choose.first().check()
  await expect(page.getByRole('alert')).toContainText('2. Apex GT')
  await page.locator('#route-direction').selectOption('-1')
  await expect(page.getByRole('button', { name: 'Добавить в группу' })).toHaveCount(0)
  await page.locator('#route-direction').selectOption('1')
  await page.getByRole('button', { name: 'Добавить в группу' }).click()
  await expect(page.locator('.assignment')).toHaveCount(1)
  await page.locator('.assignment').getByRole('button', { name: 'Изменить' }).click()
  await page.getByRole('checkbox', { name: /Синхронизировать/ }).check()
  await page.getByRole('button', { name: 'Применить' }).click()
  await save.click()
  await expect(save).toBeDisabled()
  await page.reload()
  await expect(page.locator('.page-controls')).toContainText('Шины')
  await page.keyboard.down('F7')
  await page.keyboard.down('F7')
  await page.keyboard.up('F7')
  await expect(page.locator('.page-controls')).toContainText('Шасси')
  const offsets = await page.evaluate(async () => (await import('/src/bridge.ts')).frame.value.pageOffsets)
  expect(offsets).toEqual({ left: 3, right: 1 })
  const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('accoverlay.preview')!).config)
  expect(saved.layouts.default.extras.map((w: { options: { page: number } }) => w.options.page)).toEqual([2, 4])
  expect(saved.pageRoutes[0].targets.map((t: { widget: string }) => t.widget)).toEqual(['right', 'left'])
})

test('назначение кнопки на телефон сохраняет адреса панелей и не меняет страницы ПК', async ({ page }) => {
  await prepare(page)
  await page.evaluate(async () => {
    const { mobileProfiles, mobileStatus } = await import('/src/mobile.ts')
    const { config } = await import('/src/bridge.ts')
    const phone = { name: 'Pixel', id: 'phone' }
    mobileStatus.value = { ...mobileStatus.value, devices: [phone] }
    mobileProfiles.value = { ...mobileProfiles.value, phone: {
      revision: 0, profile: JSON.parse(JSON.stringify(config.value)),
    } }
  })
  await page.getByRole('button', { name: /Назначить кнопку/ }).click()
  await press(page, 'PageDown')
  const phone = page.locator('fieldset').filter({ hasText: 'Pixel' })
  await phone.getByRole('checkbox', { name: /Все панели/ }).check()
  await page.getByRole('checkbox', { name: /Свайп/ }).check()
  await page.getByRole('button', { name: 'Переназначить' }).click()
  const save = page.getByRole('button', { name: 'Сохранить настройки' })
  await save.click()
  await expect(save).toBeDisabled()
  const saved = await page.evaluate(() => JSON.parse(localStorage.getItem('accoverlay.preview')!).config)
  expect(saved.pageBindings).toEqual(['PageUp', null])
  expect(saved.pageRoutes[0]).toMatchObject({ binding: 'PageDown', targets: [{ device: 'phone' }], swipe: true })
  await page.getByRole('button', { name: 'Мой HUD' }).click()
  await page.keyboard.press('PageDown')
  await expect(page.locator('.page-controls')).toContainText('Шины')
})
