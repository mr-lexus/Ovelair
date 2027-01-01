import { test, expect } from '@playwright/test'

test('из карточки открывается справка о приборе, а поиск меняет результат', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Виджеты', exact: true }).click()
  await page.locator('[data-widget="fuel-margin"] .catalog-preview-button').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Справка' }).click()
  const help = page.locator('.handbook')
  await expect(help.getByRole('heading', { name: 'Баланс топлива' })).toBeVisible()
  await expect(help).toContainText('+1,2')
  await help.getByRole('searchbox').fill('дистанции')
  await help.getByRole('button', { name: 'Дельта по дистанции' }).click()
  await expect(help.getByRole('heading', { name: 'Дельта по дистанции' })).toBeVisible()
  await help.getByRole('button', { name: /В каталог/ }).click()
  await expect(page.locator('.catalog-card')).toHaveCount(147)
})

test('настройки обновлений и изолированная страница SimGym доступны вне HUD', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', {name: 'Настройки', exact:true}).click()
  await page.getByRole('button', {name: 'Обновления', exact:true}).click()
  await expect(page.locator('.update-panel select')).toHaveValue('beta')
  // Serve the production document as GitHub Pages does, without Vite's development client.
  await page.route('**/docs/discover/ru/index.html', route =>
    route.fulfill({ path: 'docs/discover/ru/index.html', contentType: 'text/html; charset=utf-8' }))
  await page.getByRole('button', {name: 'Приложения', exact:true}).click()
  const iframe = page.locator('.discover iframe')
  await expect(iframe).toHaveAttribute('sandbox','')
  await expect(iframe.contentFrame().locator('h1')).toHaveText('SimGym')
  await expect(iframe.contentFrame().locator('script')).toHaveCount(0)
})

test('Android на сайте показывает демо и листает все мобильные примеры', async ({ page }) => {
  await page.setViewportSize({width: 390, height: 844})
  await page.goto('/docs/ru/#android')
  const phone = page.locator('#android')
  await phone.locator('.phone-screen').click()
  await expect(phone.locator('video')).toHaveJSProperty('paused',false)
  await expect(phone.locator('.phone-switch')).toContainText('1 / 144')
  await phone.getByRole('button', { name:'Следующий прибор' }).click()
  await expect(phone.locator('.phone-switch')).toContainText('2 / 144')
  await phone.locator('.phone-screen').press('ArrowLeft')
  await expect(phone.locator('.phone-switch')).toContainText('1 / 144')
  await phone.locator('.phone-screen').press('Escape')
  await expect(phone.locator('video')).toHaveJSProperty('paused',true)
  await page.goto('/docs/discover/mobile/ru/index.html')
  await expect(page.locator('a')).toHaveAttribute('href','https://mr-lexus.github.io/SimGym/ru/#training')
})
