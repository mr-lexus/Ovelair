import { expect, test } from '@playwright/test'

test('настройка игр показывает изменения и ждёт свежих данных после установки', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Настройки', exact: true }).click()
  // Keep the desktop app in browser mode. Only the game panel sees simulated IPC.
  await page.evaluate(() => {
    const status = {
      targets: [
        { game: 'assettoCorsa', state: 'missing', file: '' },
        { game: 'competizione', state: 'ready', file: 'Config/broadcasting.json' },
      ],
      sources: ['waiting', 'live'],
      backups: [] as string[],
    }
    Object.assign(window, { isTauri: true, __TAURI_INTERNALS__: {
      async invoke(cmd: string, args: { acc?: boolean; selected?: boolean[]; refresh?: boolean }) {
        if (cmd === 'game_setup_status') {
          if (!args.refresh && status.backups.length) status.sources[0] = 'live'
          return structuredClone(status)
        }
        if (cmd === 'select_game_folder' && args.acc === false) {
          status.targets[0].state = 'update'
          status.targets[0].file = 'AC/apps/python/Ovelair/Ovelair.py'
          return true
        }
        if (cmd === 'setup_games' && JSON.stringify(args.selected) === '[true,false]') {
          status.targets[0].state = 'ready'
          status.backups.push(status.targets[0].file + '.ovelair-1.bak')
          return structuredClone(status)
        }
        throw Error('Unexpected game setup request')
      },
    } })
  })
  await page.getByRole('button', { name: 'Подключение к играм' }).click()
  const setup = page.getByRole('button', { name: 'Настроить', exact: true })
  await expect(setup).toBeDisabled()
  await page.getByRole('button', { name: 'Выбрать папку · Assetto Corsa', exact: true }).click()
  await expect(page.getByText(/будет обновлён до версии 3/)).toBeVisible()
  await setup.click()
  await expect(page.getByText(/Ovelair\.py\.ovelair-1\.bak/)).toBeVisible()
  await expect(setup).toBeDisabled()
  await expect(page.getByText('Данные поступают')).toHaveCount(2)
})
