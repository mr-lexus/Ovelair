<script setup lang="ts">
import { vt } from './i18n'
import { computed, onMounted, onBeforeUnmount, ref } from 'vue'
import { labels, type Guide, type Widget, type Point, type Telemetry, type HudTheme } from './model'
import type { Units } from './widgets/telemetry-types'
import { widgetTitle } from './layout-presets'
import HudImage from './HudImage.vue'
import type { Snapshot } from './hud-preview'
const props = defineProps<{
  widgets: Widget[]
  guideGrid?: Guide[]
  data: Telemetry
  editing?: boolean
  referenceWidth?: number
  selected?: string
  units?: Units
  theme?: HudTheme
}>()
const emit = defineEmits<{
  select: [id: string, handle: 'body' | 'at' | 'end']
  move: [id: string, delta: Point, handle: 'body' | 'at' | 'end']
}>()
const surface = ref<HTMLElement>()
let drag: {
  id: string
  handle: 'body' | 'at' | 'end'
  x: number
  y: number
  pointer: number
} | null = null
function grab(
  e: PointerEvent,
  w: Widget,
  handle: 'body' | 'at' | 'end' = 'body',
) {
  if (!props.editing || !surface.value || e.button !== 0) return
  e.preventDefault()
  emit('select', w.id, handle)
  drag = { id: w.id, handle, x: e.clientX, y: e.clientY, pointer: e.pointerId }
  surface.value.focus({ preventScroll: true })
  surface.value.setPointerCapture(e.pointerId)
}
function slide(e: PointerEvent) {
  if (!drag || e.pointerId !== drag.pointer || !surface.value) return
  const rect = surface.value.getBoundingClientRect()
  emit(
    'move',
    drag.id,
    {
      x: (e.clientX - drag.x) / rect.width,
      y: (e.clientY - drag.y) / rect.height,
    },
    drag.handle,
  )
  drag.x = e.clientX
  drag.y = e.clientY
}

const displayWidth = ref(0), displayHeight = ref(0), density = ref(window.devicePixelRatio || 1)
let observer: ResizeObserver
let densityQuery: MediaQueryList
function measure() {
  const box = surface.value?.getBoundingClientRect()
  if (box) { displayWidth.value = box.width; displayHeight.value = box.height }
  density.value = window.devicePixelRatio || 1
}
function monitorDpi() {
  measure()
  densityQuery = matchMedia(`(resolution: ${density.value}dppx)`)
  densityQuery.addEventListener('change', monitorDpi, { once: true })
}
onMounted(() => {
  observer = new ResizeObserver(measure)
  observer.observe(surface.value!)
  monitorDpi()
})
onBeforeUnmount(() => { observer?.disconnect(); densityQuery?.removeEventListener('change', monitorDpi) })
const zoom = computed(() => displayWidth.value / (props.referenceWidth || displayWidth.value || 1))
const pixelWidth = computed(() => Math.round(displayWidth.value * density.value))
const pixelHeight = computed(() => Math.round(displayHeight.value * density.value))
const scale = computed(() => Math.max(.04, zoom.value * density.value))
const guides = computed(() => props.widgets.filter(w => w.type === 'guide'))
const sizes = ref<Record<string, { width: number; height: number }>>({})
function remember(id: string, value: Snapshot) {
  const width = value.width / density.value, height = value.height / density.value
  if (sizes.value[id]?.width !== width || sizes.value[id]?.height !== height) sizes.value[id] = { width, height }
}
const pos = (p: Point) => ({ left: p.x * 100 + '%', top: p.y * 100 + '%' })
</script>
<template>
  <div
    ref="surface"
    tabindex="-1"
    class="scene"
    :class="{ interactive: editing }"
    :data-hud-theme="theme ?? 'classic'"
    @pointermove="slide"
    @pointerup="drag = null"
    @lostpointercapture="drag = null"
    @pointercancel="drag = null"
  >
    <HudImage v-if="!editing || guides.length" class="scene-image" :data-reference-width="referenceWidth || displayWidth"
      :widgets="editing ? guides : widgets" :data="data" :units="units" :theme="theme"
      :grid="!!guideGrid" :editing="editing" :width="pixelWidth" :height="pixelHeight" :scale="scale" />
    <template v-if="editing">
      <template v-for="w in widgets" :key="w.id">
        <button v-if="w.type !== 'guide'" type="button" class="hud-item" :class="{ selected: selected === w.id, 'side-lights': w.type === 'extra' && w.key === 'understeer' }"
          :aria-label="w.type === 'extra' ? widgetTitle(w.key) : w.lamps.map(l => labels[l.signal]).join(' + ')"
          :style="{ ...pos(w.at), width: (sizes[w.id]?.width ?? 16) + 'px', height: (sizes[w.id]?.height ?? 16) + 'px',
            transform: w.type === 'assist' ? 'translate(-50%, -50%)' : 'translate(' + (-100*w.at.x) + '%, ' + (-100*w.at.y) + '%)' }"
          @focus="emit('select', w.id, 'body')" @pointerdown="grab($event,w)" @click="emit('select',w.id,'body')">
          <HudImage v-if="pixelWidth" :widgets="[w]" :data="data" :units="units" :theme="theme" editing tile
            :width="1" :height="1" :scale="scale" @rendered="remember(w.id,$event)" />
        </button>
        <template v-else>
          <svg
            v-if="w.end"
            class="guide-hit"
            viewBox="0 0 1 1"
            preserveAspectRatio="none"
          >
            <line
              :x1="w.at.x"
              :y1="w.at.y"
              :x2="w.end.x"
              :y2="w.end.y"
              stroke="transparent"
              stroke-width="18"
              vector-effect="non-scaling-stroke"
              @pointerdown="grab($event, w)"
            />
          </svg>
          <button
            class="handle"
            :class="{ selected: selected === w.id }"
            :style="pos(w.at)"
            :aria-label="w.end ? vt('Начало отрезка') : vt('Точка')"
            @focus="emit('select', w.id, w.end ? 'at' : 'body')"
            @pointerdown="grab($event, w, w.end ? 'at' : 'body')"
          />
          <button
            v-if="w.end"
            class="handle"
            :class="{ selected: selected === w.id }"
            :style="pos(w.end)"
            :aria-label="vt('Конец отрезка')"
            @focus="emit('select', w.id, 'end')"
            @pointerdown="grab($event, w, 'end')"
          />
        </template>
      </template>
    </template>
  </div>
</template>

<style scoped>
.scene-image { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
.hud-item { position: absolute; padding: 0; margin: 0; border: 0; border-radius: 0; min-height: 0; background: transparent; outline: 1px dashed #a4b19e; cursor: move; }
.hud-item.selected { outline-color: var(--lime); }
.hud-item.side-lights { pointer-events: none; }
.side-lights::before, .side-lights::after { content: ''; position: absolute; top: 0; height: 100%; aspect-ratio: 0.32; max-width: 32%; pointer-events: auto; }
.side-lights::before { left: 0; }
.side-lights::after { right: 0; }
.hud-item img { display: block; width: 100%; height: 100%; pointer-events: none; }
</style>
