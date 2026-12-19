<script setup lang="ts">
import { vt } from '../i18n'
import { computed } from 'vue'
import type { Extra, HudTheme, Signal } from '../model'
import { addons } from './addons'
import appearance from './appearance.json'
import { cockpitPages, overviewPage, widgetByKey } from './catalog'
import BorderPalette from './BorderPalette.vue'
import WheelThresholds from './WheelThresholds.vue'
import WidgetOptions from './WidgetOptions.vue'
import { widgetTitle } from '../layout-presets'

const props = defineProps<{ widget: Extra; theme?: HudTheme; previewSignal: Signal }>()
const emit = defineEmits<{ preview: [signal: Signal] }>()
const custom = computed(() => addons.get(props.widget.key)?.settings)
const instrument = computed(() => widgetByKey.get(props.widget.key)?.cockpit)
const borderWidth = appearance.assistBorderWidth
const thickness = computed(() => props.widget.options.assistBorderWidth ?? borderWidth.default)
</script>

<template>
  <fieldset class="widget-inspector">
    <legend>{{ widgetTitle(widget.key) }}</legend>
    <label><input type="checkbox" :checked="widget.enabled !== false" @change="widget.enabled = ($event.target as HTMLInputElement).checked" /> {{ vt('Показывать виджет') }}</label>
    <label>{{ vt('Размер') }} <input type="range" min="0.5" max="2" step="0.05" :value="widget.scale ?? 1" @input="widget.scale = ($event.target as HTMLInputElement).valueAsNumber" /><output>{{ Math.round((widget.scale ?? 1) * 100) }}%</output></label>
    <label>{{ vt('Непрозрачность виджета') }} <input type="range" min="0.15" max="1" step="0.05" :value="widget.opacity ?? 1" @input="widget.opacity = ($event.target as HTMLInputElement).valueAsNumber" /><output>{{ Math.round((widget.opacity ?? 1) * 100) }}%</output></label>
    <template v-if="instrument">
      <label>{{ vt('Стартовая страница') }}
        <select :value="widget.options.page ?? overviewPage" @change="widget.options.page = Number(($event.target as HTMLSelectElement).value)">
          <option v-for="{ id, label } in cockpitPages" :key="id" :value="id">{{ vt(label) }}</option>
        </select>
      </label>
      <label>{{ vt('Акцент') }} <input type="color" :value="widget.accent ?? instrument"
        @input="widget.accent = ($event.target as HTMLInputElement).value" />
        <button type="button" class="text-btn" @click="delete widget.accent">{{ vt('Сбросить цвет') }}</button>
      </label>
      <label>{{ vt('Сигнал переключения') }}
        <input type="range" min="70" max="100" step="1" :value="widget.options.shiftAt ?? 96"
          @input="widget.options.shiftAt = ($event.target as HTMLInputElement).valueAsNumber" />
        <output>{{ widget.options.shiftAt ?? 96 }}%</output>
      </label>
      <div @input="emit('preview', 'tcActive')">
        <label><input type="checkbox" v-model="widget.options.tcBorder" /> {{ vt('Подсветка рамки при TC') }}</label>
        <BorderPalette v-if="widget.options.tcBorder" :options="widget.options" name="tcBorderColor"
          @click="emit('preview', 'tcActive')" />
      </div>
      <div @input="emit('preview', 'absActive')">
        <label><input type="checkbox" v-model="widget.options.absBorder" /> {{ vt('Подсветка рамки при ABS') }}</label>
        <BorderPalette v-if="widget.options.absBorder" :options="widget.options" name="absBorderColor"
          @click="emit('preview', 'absActive')" />
      </div>
      <div v-if="widget.options.tcBorder || widget.options.absBorder" class="assist-border-width">
        <label>{{ vt(borderWidth.label) }}
          <input type="range" :min="borderWidth.min" :max="borderWidth.max" :step="borderWidth.step"
            :aria-label="vt(borderWidth.label)" :value="thickness"
            @input="widget.options.assistBorderWidth = ($event.target as HTMLInputElement).valueAsNumber" />
          <output>{{ thickness }} px</output>
        </label>
        <button type="button" class="text-btn" :title="vt('Сбросить толщину рамки')" :aria-label="vt('Сбросить толщину рамки')"
          @click="delete widget.options.assistBorderWidth">↺</button>
        <div v-if="widget.options.tcBorder && widget.options.absBorder" class="border-preview" role="group" :aria-label="vt('Предпросмотр')">
          {{ vt('Предпросмотр') }}
          <button type="button" :aria-pressed="previewSignal === 'tcActive'" @click="emit('preview', 'tcActive')">TC</button>
          <button type="button" :aria-pressed="previewSignal === 'absActive'" @click="emit('preview', 'absActive')">ABS</button>
        </div>
      </div>
      <WheelThresholds :key="widget.id + '-tyres'" :options="widget.options" />
      <WheelThresholds :key="widget.id + '-brakes'" :options="widget.options" brakes />
    </template>
    <WidgetOptions v-else-if="widgetByKey.has(widget.key)" :widget-key="widget.key" :options="widget.options"
      :widget="widget" :theme="theme" />
    <details v-else-if="custom">
      <summary>{{ vt('Дополнительные настройки') }}</summary>
      <label>{{ vt('Цвет') }} <input type="color" :value="widget.accent ?? (theme === 'gt90' ? '#e9ac5e' : '#b4f779')" @input="widget.accent = ($event.target as HTMLInputElement).value" /></label>
      <WidgetOptions :widget-key="widget.key" :options="widget.options" />
      <component v-if="custom" :is="custom" :widget="widget" />
    </details>
  </fieldset>
</template>
