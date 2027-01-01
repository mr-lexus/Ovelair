<script setup lang="ts">
import { computed } from 'vue'
import Scene from './Scene.vue'
import HudImage from './HudImage.vue'
import { activeGuideLayout, newLayout, setGuidePreset, type HudTheme, type Telemetry, type View } from './model'
import { makeWidget } from './layout-presets'
import { isCockpit } from './widgets/catalog'
import type { Units } from './widgets/telemetry-types'

const props = defineProps<{ widgetKey: string; data: Telemetry; units: Units; theme?: HudTheme; scale?: number; thumbnail?: boolean; guideNudge?: number; page?: number; sampleWidget?: ReturnType<typeof makeWidget> }>()
const guide = computed(() => {
  const key = props.widgetKey
  if (key !== 'grid' && key !== 'gates' && key !== 'markers') return
  const view: View = { aspect: 16 / 9, widgets: [] }
  setGuidePreset(view, key, 16 / 9)
  const layout = activeGuideLayout(view)
  if (props.guideNudge && layout) {
    for (const [index, widget] of layout.widgets.entries()) {
      widget.at.x += props.guideNudge * (index === 0 ? -1 : 1)
      if (widget.end) widget.end.x += props.guideNudge * (index === 0 ? -0.4 : 0.4)
    }
  }
  return layout
})
const assists = newLayout('Пример').widgets
assists[0].at = { x: 0.5, y: 0.5 }
assists[0].lamps.forEach((lamp) => { lamp.idle = true })
const widget = computed(() => {
  if (props.sampleWidget) return props.sampleWidget
  const sample = makeWidget(props.widgetKey, { x: 0.5, y: 0.5 }, 'gallery-preview')
  if (sample.key === 'understeer') sample.options.span = 420
  if (props.page !== undefined && isCockpit(props.widgetKey)) sample.options.page = props.page
  return sample
})
</script>

<template>
  <div class="widget-preview" :data-hud-theme="theme ?? 'classic'" :class="{ 'guide-preview': guide }">
    <Scene
      v-if="guide || widgetKey === 'assist'"
      :widgets="guide?.widgets ?? assists" :data="data" :units="units" :theme="theme"
      :guide-grid="widgetKey === 'grid' ? guide?.widgets : undefined"
    />
    <!-- A tile is fitted to the reference screen before cropping to its own bounds. -->
    <HudImage v-else :widgets="[widget]" :data="data" :units="units" :theme="theme"
      :width="Math.round(1920 * (scale ?? 1))" :height="Math.round(1080 * (scale ?? 1))"
      :scale="scale ?? 1" :thumbnail="thumbnail" editing tile />
  </div>
</template>

<style scoped>
.widget-preview > img { max-width: 95%; max-height: 90%; width: auto; height: auto; object-fit: contain; }
</style>
