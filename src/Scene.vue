<script setup lang="ts">
import { vt } from './i18n'
import { computed, onMounted, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { labels, type Guide, type Widget, type Point, type Size, type Telemetry, type HudTheme } from './model'
import { snapLines, transform, usableArea, widgetBox, type Box, type Grip, type Marks, type Metrics } from './widget-geometry'
import type { Units } from './widgets/telemetry-types'
import { widgetTitle } from './layout-presets'
import HudImage from './HudImage.vue'
import type { Snapshot } from './hud-preview'
const props = defineProps<{
  widgets: Widget[]
  guideGrid?: Guide[]
  data: Telemetry
  editing?: boolean
  mobile?: boolean
  referenceWidth?: number
  referenceHeight?: number
  safe?: number[]
  edgeToEdge?: boolean
  protectCutout?: boolean
  snap?: boolean
  selected?: string
  units?: Units
  theme?: HudTheme
}>()
const emit = defineEmits<{
  select: [id: string, handle: 'body' | 'at' | 'end']
  move: [id: string, delta: Point, handle: 'body' | 'at' | 'end']
  metrics: [value: Metrics | undefined]
}>()
const surface = ref<HTMLElement>()
const marks = ref<Marks>({})
let drag: {
  widget: Widget
  handle: 'body' | 'at' | 'end'
  x: number
  y: number
  pointer: number
  resize?: { start: Box; metrics: Metrics; grip: Grip | 'body'; lines: ReturnType<typeof snapLines> }
} | null = null
function grab(
  e: PointerEvent,
  w: Widget,
  handle: 'body' | 'at' | 'end' = 'body',
  grip: Grip | 'body' = 'body',
) {
  if (!props.editing || !surface.value || e.button !== 0 || drag) return
  e.preventDefault()
  emit('select', w.id, handle)
  surface.value.focus({ preventScroll: true })
  if (w.type === 'extra' && (w.locked || !bases.has(w.id))) return
  drag = { widget: w, handle, x: e.clientX, y: e.clientY, pointer: e.pointerId }
  if (w.type === 'extra') {
    const metrics = { area: area.value, base: bases.get(w.id)!, safe: protection.value }
    const others = props.widgets.filter(other => other.id !== w.id && other.type !== 'guide' && bases.has(other.id))
    drag.resize = { grip, start: widgetBox(w, metrics), metrics, lines: snapLines(area.value, others.map(boxOf)) }
  }
  surface.value.setPointerCapture(e.pointerId)
}
function finish() {
  drag = null
  marks.value = {}
}
function slide(e: PointerEvent) {
  if (!drag || e.pointerId !== drag.pointer || !surface.value) return
  const rect = surface.value.getBoundingClientRect()
  if (drag.resize && drag.widget.type === 'extra') {
    const { metrics, start, grip, lines } = drag.resize
    const delta = { x: (e.clientX - drag.x) / zoom.value, y: (e.clientY - drag.y) / zoom.value }
    marks.value = transform(drag.widget, metrics, start, delta, grip, lines,
      props.snap && !e.altKey ? 5 / zoom.value : -1)
    return
  }
  emit(
    'move',
    drag.widget.id,
    {
      x: (e.clientX - drag.x) / (rect.width * area.value.width / screen.value.width),
      y: (e.clientY - drag.y) / (rect.height * area.value.height / screen.value.height),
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
const screen = computed(() => ({
  width: props.referenceWidth || displayWidth.value || 1,
  height: props.referenceHeight || displayHeight.value / zoom.value || 1,
}))
const area = computed(() => usableArea(screen.value, props.safe, props.edgeToEdge))
const inset = computed(() => usableArea(screen.value, props.safe))
const hasCutout = computed(() => inset.value.width < screen.value.width || inset.value.height < screen.value.height)
const protection = computed(() => props.edgeToEdge && props.protectCutout !== false && hasCutout.value ? props.safe : undefined)
const pixelWidth = computed(() => Math.round(area.value.width * zoom.value * density.value))
const pixelHeight = computed(() => Math.round(area.value.height * zoom.value * density.value))
const scale = computed(() => Math.max(.04, zoom.value * density.value))
const guides = computed(() => props.widgets.filter(w => w.type === 'guide'))
const bases = reactive(new Map<string, Size>())
function remember(id: string, value: Snapshot) {
  const region = value.regions[0]
  if (!region) return
  const width = region.baseWidth, height = region.baseHeight, last = bases.get(id)
  if (!last || last.width !== width || last.height !== height) bases.set(id, { width, height })
}
function boxOf(w: Widget): Box {
  const base = bases.get(w.id) || { width: 16, height: 16 }
  const { width, height } = area.value
  return w.type === 'extra' ? widgetBox(w, { area: area.value, base, safe: protection.value }) :
    { ...base, x: w.at.x * width - base.width / 2, y: w.at.y * height - base.height / 2 }
}
const selectedExtra = computed(() => props.widgets.find(w => w.id === props.selected && w.type === 'extra'))
const metrics = computed(() => {
  const base = selectedExtra.value && bases.get(selectedExtra.value.id)
  return base && { area: area.value, base, safe: protection.value }
})
watch(metrics, value => emit('metrics', value))
watch([() => area.value.x, () => area.value.y, () => area.value.width, () => area.value.height], finish)
const corners: Grip[] = ['nw', 'ne', 'se', 'sw']
const sides: Grip[] = ['n', 'e', 's', 'w']
function boxStyle(box: Box, parent: Size) {
  return { left: box.x / parent.width * 100 + '%', top: box.y / parent.height * 100 + '%',
    width: box.width / parent.width * 100 + '%', height: box.height / parent.height * 100 + '%' }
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
    @pointerup="finish"
    @lostpointercapture="finish"
    @pointercancel="finish"
  >
    <div class="scene-workspace" :style="boxStyle(area,screen)">
    <HudImage v-if="!editing || guides.length" class="scene-image" :data-reference-width="referenceWidth || displayWidth"
      :widgets="editing ? guides : widgets" :data="data" :units="units" :theme="theme"
      :safe="protection" :grid="!!guideGrid" :editing="editing" :mobile="mobile" :width="pixelWidth" :height="pixelHeight" :scale="scale" />
    <template v-if="editing">
      <template v-for="w in widgets" :key="w.id">
        <button v-if="w.type !== 'guide'" type="button" class="hud-item" :class="{ selected: selected === w.id, locked: w.type === 'extra' && w.locked, 'side-lights': w.type === 'extra' && w.key === 'understeer' }"
          :aria-label="w.type === 'extra' ? widgetTitle(w.key) : w.lamps.map(l => labels[l.signal]).join(' + ')"
          :style="boxStyle(boxOf(w),area)"
          @focus="emit('select', w.id, 'body')" @pointerdown="grab($event,w)" @click="emit('select',w.id,'body')">
          <HudImage v-if="pixelWidth" :widgets="[w]" :data="data" :units="units" :theme="theme" editing tile
            :mobile="mobile" :safe="protection" :width="pixelWidth" :height="pixelHeight" :scale="scale" @rendered="remember(w.id,$event)" />
          <template v-if="w.type === 'extra' && selected === w.id && !w.locked && bases.has(w.id)">
            <span v-for="grip in w.frame ? [...corners,...sides] : corners" :key="grip"
              aria-hidden="true" class="resize-grip" :data-grip="grip" @pointerdown.stop="grab($event,w,'body',grip)" />
          </template>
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
      <i v-if="marks.x !== undefined" class="snap-line vertical" :style="{ left: marks.x / area.width * 100 + '%' }" />
      <i v-if="marks.y !== undefined" class="snap-line horizontal" :style="{ top: marks.y / area.height * 100 + '%' }" />
    </template>
    </div>
    <div v-if="hasCutout && (editing || !edgeToEdge)" class="cutout-mask" aria-hidden="true" :style="boxStyle(inset, screen)" />
  </div>
</template>

<style scoped>
.scene-workspace { position: absolute; }
.cutout-mask { position: absolute; pointer-events: none; outline: 1px dashed #ffbf79; box-shadow: 0 0 0 100vmax #161b22ad; }
.snap-line { position: absolute; pointer-events: none; background: #68dafd; }
.vertical { width: 1px; inset-block: 0; }
.horizontal { height: 1px; inset-inline: 0; }
.scene-image { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
.hud-item { position: absolute; padding: 0; margin: 0; border: 0; border-radius: 0; min-height: 0; background: transparent; outline: 1px dashed #a4b19e; cursor: move; }
.hud-item.selected { outline-color: var(--lime); }
.hud-item.locked { cursor: default; outline-style: dotted; }
.resize-grip {
  position: absolute; z-index: 1; pointer-events: auto; width: 14px; height: 14px;
  left: 50%; top: 50%; transform: translate(-50%, -50%); touch-action: none;
}
.resize-grip::after {
  content: ''; position: absolute; inset: 3px; border-radius: 2px; background: var(--lime);
  box-shadow: 0 0 0 1px #151b21;
}
.resize-grip:hover::after { inset: 2px; }
[data-grip^=n] { top: 0; cursor: ns-resize; }
[data-grip^=s] { top: 100%; cursor: ns-resize; }
[data-grip$=w] { left: 0; cursor: ew-resize; }
[data-grip$=e] { left: 100%; cursor: ew-resize; }
[data-grip=nw], [data-grip=se] { cursor: nwse-resize; }
[data-grip=ne], [data-grip=sw] { cursor: nesw-resize; }
.hud-item.side-lights { pointer-events: none; }
.side-lights::before, .side-lights::after { content: ''; position: absolute; top: 0; height: 100%; aspect-ratio: 0.32; max-width: 32%; pointer-events: auto; }
.side-lights::before { left: 0; }
.side-lights::after { right: 0; }
.hud-item img { display: block; width: 100%; height: 100%; pointer-events: none; }
</style>
