import { expect, test, type Page } from '@playwright/test'

// Use the same Vite bridge as the running editor, without starting either game.
async function simulator(page: Page, name: 'assettoCorsa' | 'competizione') {
  await page.evaluate(async simulator => {
    const { frame } = await import('/src/bridge.ts')
    frame.value = { ...frame.value, simulator, demo: false }
  }, name)
}

test('все карточки AC рисуются, а смена игры обновляет открытый пример', async ({ page }) => {
  await page.goto('/')
  const widgets = page.getByRole('button', { name: 'Виджеты', exact: true })
  await expect(widgets).toBeVisible()
  await simulator(page, 'assettoCorsa')
  await widgets.click()
  const cards = page.locator('.catalog-card')
  await expect(cards).toHaveCount(147)
  await expect(cards.locator('img[aria-busy=false]')).toHaveCount(147, { timeout: 20000 })
  const empty = await cards.evaluateAll(async nodes => {
    const missing = []
    const canvas = document.createElement('canvas')
    const ctx = canvas.getContext('2d', { willReadFrequently: true })!
    for (const card of nodes) {
      const image = card.querySelector('img')!
      await image.decode()
      canvas.width = image.naturalWidth
      canvas.height = image.naturalHeight
      ctx.drawImage(image, 0, 0)
      const pixels = ctx.getImageData(0, 0, canvas.width, canvas.height).data
      if (canvas.width < 8 || canvas.height < 8 || !pixels.some((v, i) => i % 4 === 3 && v > 0)) {
        missing.push(card.getAttribute('data-widget'))
      }
    }
    return missing
  })
  expect(empty).toEqual([])
  await page.locator('[data-widget="brake-life"] button').click()
  const detail = page.getByRole('dialog')
  await expect(detail.getByRole('heading')).toHaveText('Пик температуры тормозов')
  const image = detail.locator('img[aria-busy=false]')
  await expect(image).toBeVisible()
  const ac = await image.getAttribute('src')
  await simulator(page, 'competizione')
  await expect(detail.getByRole('heading')).toHaveText('Колодки и диски')
  await expect(image).toBeVisible()
  await expect.poll(() => image.getAttribute('src')).not.toBe(ac)
})

test('настройки AC меняют период пика и скрывают неприменимые пороги толщины', async ({ page }) => {
  await page.goto('/')
  const edit = page.getByRole('button', { name: 'Настроить HUD' })
  await expect(edit).toBeVisible()
  await simulator(page, 'assettoCorsa')
  await edit.click()
  await page.getByRole('button', { name: 'Добавить виджет' }).click()
  await page.locator('.catalog-card[data-widget="brake-life"]').click()
  const settings = page.locator('.widget-inspector')
  await settings.getByText('Дополнительные настройки').click()
  const period = settings.getByRole('combobox', { name: 'Период' })
  await expect(period).toHaveValue('pads')
  await expect(settings.getByText(/Нижний порог, мм/)).toHaveCount(0)
  await period.selectOption({ label: 'Текущий круг' })
  await expect(period).toHaveValue('discs')
  await page.getByRole('button', { name: 'Сохранить', exact: true }).click()
  await page.reload()
  await expect(page.getByRole('button', { name: 'Колодки и диски', exact: true })).toBeVisible()
})
