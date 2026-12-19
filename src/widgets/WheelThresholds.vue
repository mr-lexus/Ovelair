<script setup lang="ts">
import { computed, ref } from 'vue'
import { vt } from '../i18n'
import type { Options } from './addons'
import { brakeCellOptions, brakeRanges, tyreRanges, validPanelRange, type PanelRange } from './catalog'

const props = defineProps<{ options: Options; field?: string; brakes?: boolean }>()
const isBrake = computed(() => props.brakes || props.field === 'brake-temp')
const ranges = computed(() => isBrake.value ? brakeRanges : tyreRanges.filter(r => !props.field || r.key === props.field))
const values = computed(() => props.field === 'brake-temp' ? brakeCellOptions(props.options) : props.options)
const resetLabel = computed(() => vt(isBrake.value ? 'Сбросить пороги тормозов' : 'Сбросить пороги шин'))
const error = ref('')

function change(event: Event, range: PanelRange, key: string) {
  const input = event.target as HTMLInputElement
  const value = input.valueAsNumber
  error.value = ''
  if (!input.validity.valid) {
    error.value = input.validationMessage
  } else if (!validPanelRange(range, { ...values.value, [key]: value })) {
    error.value = vt('Нижний порог должен быть меньше верхнего.')
  } else {
    props.options[key] = value
    return
  }
  const setting = range.limits.find(s => s.key === key)!
  input.value = String(values.value[key] ?? setting.panelDefault)
}

function reset() {
  for (const range of ranges.value) {
    for (const limit of range.limits) props.options[limit.key] = limit.panelDefault
  }
  error.value = ''
}
</script>

<template>
  <details class="wheel-thresholds" :class="isBrake ? 'brake-thresholds' : 'tyre-thresholds'" :open="!!field">
    <summary>{{ vt(isBrake ? 'Пороги тормозов' : 'Пороги шин') }}</summary>
    <div class="legend">
      <span class="low">{{ vt('Ниже') }}</span>
      <span class="normal">{{ vt('В норме') }}</span>
      <span class="high">{{ vt('Выше') }}</span>
      <button type="button" class="text-btn" :aria-label="resetLabel" :title="resetLabel" @click="reset">↺</button>
    </div>
    <div class="ranges">
      <div v-for="range in ranges" :key="range.key" class="range">
        <span>{{ vt(range.label) }}</span>
        <input v-for="s in range.limits" :key="s.key" type="number" required
          :min="s.min" :max="s.max" :step="s.step" :aria-label="vt(s.label)" :title="vt(s.label)"
          :value="values[s.key] ?? s.panelDefault" @change="change($event, range, s.key)" />
      </div>
    </div>
    <small v-if="error" class="error" role="alert">{{ error }}</small>
    <small v-else>{{ vt('0 отключает соответствующий порог.') }}</small>
  </details>
</template>

<style scoped>
.wheel-thresholds { min-width: 0; font-size: 13px; }
summary { cursor: pointer; font-weight: 600; }
.legend, .range { display: flex; align-items: center; gap: 6px; }
.legend { margin: 4px 0; gap: 12px; }
.legend button { margin-left: auto; }
.low { color: #62baff; }
.normal { color: #47edb0; }
.high { color: #ff6273; }
.ranges { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr)); gap: 6px 22px; }
.range span { flex: 1; }
.wheel-thresholds .range input { width: 66px; margin: 0; padding: 4px; font-variant-numeric: tabular-nums; }
.range input:first-of-type { box-shadow: inset 0 -2px #62baff; }
.range input:last-of-type { box-shadow: inset 0 -2px #ff6273; }
@media (max-height: 670px) {
  .wheel-thresholds .range input { height: 27px; }
}
small { display: block; margin-top: 5px; }
</style>
