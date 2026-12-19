<script setup lang="ts">
import brandMark from './assets/ovelair-mark.png'
import { vt } from './i18n'
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type { UnlistenFn } from '@tauri-apps/api/event'

const props = defineProps<{ native: boolean }>()
const win = props.native ? getCurrentWindow() : undefined
const maximized = ref(false)
let unlisten: UnlistenFn | undefined
async function update() { maximized.value = await win?.isMaximized() ?? false }
onMounted(async () => {
  await update()
  unlisten = await win?.onResized(update)
})
onBeforeUnmount(() => unlisten?.())
</script>

<template>
  <div class="title-bar">
    <div class="caption" data-tauri-drag-region><img :src="brandMark" alt="" width="23" height="23" data-tauri-drag-region />Ovelair</div>
    <template v-if="win">
    <button type="button" :aria-label="vt('Свернуть')" :title="vt('Свернуть')" @click="win.minimize()">—</button>
    <button type="button" :aria-label="maximized ? vt('Восстановить') : vt('Развернуть')"
      :title="maximized ? vt('Восстановить') : vt('Развернуть')" @click="win.toggleMaximize()">{{ maximized ? '❐' : '□' }}</button>
    <button type="button" :aria-label="vt('Закрыть в трей')" :title="vt('Закрыть в трей')" class="caption-close" @click="win.close()">×</button>
    </template>
  </div>
</template>

<style scoped>
.title-bar { position: fixed; inset: 0 0 auto; z-index: 20; height: 32px; display: flex; background: #101318; border-bottom: 1px solid var(--border); }
.caption { flex: 1; app-region: drag; display: flex; align-items: center; gap: 6px; padding: 0 12px; font-size: 13px; font-weight: 650; user-select: none; }
button { app-region: no-drag; border: 0; border-radius: 0; padding: 0; width: 46px; color: var(--muted); background: transparent; }
button:hover { background: #3c362c; color: white; }
.caption-close:hover { background: #b52229; }
</style>
