import { defineConfig } from 'vitest/config'
import { fileURLToPath } from 'node:url'
import { previewServer } from './scripts/preview-server.ts'
import vue from '@vitejs/plugin-vue'
export default defineConfig({
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  plugins: [vue(), previewServer()],
  test: { include: ['src/**/*.test.ts'] },
  server: {
    host: '127.0.0.1',
    port: 1433,
    strictPort: true,
    watch: { ignored: [
      '**/target/**', '**/src-tauri/gen/**', '**/test-results/**',
      '**/android/.gradle/**', '**/android/.kotlin/**', '**/android/**/build/**',
    ] },
  },
})
