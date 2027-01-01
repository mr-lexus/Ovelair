import { mkdir, writeFile } from 'node:fs/promises'
import { runnerImport } from 'vite'

const assets = new URL('../android/app/src/main/assets/', import.meta.url)
const { module } = await runnerImport('./src/mobile-assets.ts')
await mkdir(assets, { recursive: true })
for (const [file, json] of Object.entries(module.androidAssets())) {
  await writeFile(new URL(file, assets), json)
}
