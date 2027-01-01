<script setup lang="ts">
import { computed, inject, onBeforeUnmount, shallowRef, watch } from 'vue'
import { hudLanguage, locale } from './i18n'
import type { HudTheme, Widget, Telemetry } from './model'
import type { Units } from './widgets/telemetry-types'
import { snapshot, thumbnail, type Snapshot } from './hud-preview'
import { originalAc } from './bridge'
import { acPreview } from './widgets/ac'

const props = defineProps<{
  widgets: Widget[]; data: Telemetry; theme?: HudTheme; units?: Units; grid?: boolean; safe?: number[]
  editing?: boolean; tile?: boolean; thumbnail?: boolean; mobile?: boolean; width: number; height: number; scale: number; label?: string
}>()
const emit = defineEmits<{ rendered: [snapshot: Snapshot] }>()
const language = inject(hudLanguage, locale)
const result = shallowRef<Snapshot>()
const failure = shallowRef('')
const loading = shallowRef(false)
const request = computed(() => ({
  // Only protected tiles depend on position. Other tiles can reuse the bitmap during a drag.
  scene: { widgets: props.tile && !props.safe ? props.widgets.map(w => ({ ...w, at: { x: .5, y: .5 } })) : props.widgets,
    mobile: props.mobile, safe: props.safe,
    theme: props.theme ?? 'classic', units: props.units, locale: language.value, editing: !!props.editing, grid: !!props.grid },
  width: props.width, height: props.height, scale: props.scale, tile: !!props.tile,
  data: originalAc.value ? acPreview(props.data) : props.data,
}))
let generation = 0
let pending = false
let running = false
async function renderLatest() {
  pending = true
  ++generation
  if (running) return
  running = true
  loading.value = true
  try {
    while (pending) {
      pending = false
      const ticket = generation
      const value = request.value
      if (!value.width || !value.height) continue
      try {
        const next = props.thumbnail
          ? await thumbnail(value, () => ticket === generation)
          : await snapshot(value)
        if (next && ticket === generation) {
          failure.value = ''
          result.value = next
          emit('rendered', next)
        }
      } catch (e) {
        if (ticket === generation) { result.value = undefined; failure.value = String(e) }
      }
    }
  } finally { running = false; loading.value = false }
}
watch(() => JSON.stringify(request.value), renderLatest, { immediate: true })
onBeforeUnmount(() => { pending = false; ++generation })
</script>
<template>
  <span v-if="failure" role="alert" class="snapshot-error">{{ failure }}</span>
  <img v-else-if="result" class="hud-snapshot" :src="'data:image/png;base64,' + result.png"
    :alt="label ?? ''" :aria-busy="loading" :data-geometry="JSON.stringify(result.regions)"
    :width="result.width" :height="result.height" draggable="false" />
</template>
