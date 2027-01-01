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
import { maxWidgetScale, minWidgetScale } from '../model'
import { fit, proportions, scaleLimit, setDimension, setScale, widgetBox, type Box, type Metrics } from '../widget-geometry'

const props = defineProps<{ widget: Extra; theme?: HudTheme; previewSignal: Signal; metrics?: Metrics }>()
const snap = defineModel<boolean>('snap')
const emit = defineEmits<{ preview: [signal: Signal] }>()
const custom = computed(() => addons.get(props.widget.key)?.settings)
const instrument = computed(() => widgetByKey.get(props.widget.key)?.cockpit)
const borderWidth = appearance.assistBorderWidth
const thickness = computed(() => props.widget.options.assistBorderWidth ?? borderWidth.default)
const box = computed(() => props.metrics && widgetBox(props.widget, props.metrics))
const fields = { x: 'X', y: 'Y', width: 'Ширина', height: 'Высота' }
const round = (n: number) => Math.round(n * 1000) / 1000
const percent = computed(() => round((props.widget.scale ?? 1) * 100))
function commit(event: Event, field: keyof Box | 'scale') {
  const input = event.target as HTMLInputElement
  if (Number.isFinite(input.valueAsNumber)) {
    if (field === 'scale') setScale(props.widget, input.valueAsNumber / 100)
    else if (props.metrics) setDimension(props.widget, props.metrics, field, input.valueAsNumber)
  }
  input.value = String(field === 'scale' ? percent.value : round(box.value![field]))
}
</script>

<template>
  <fieldset class="widget-inspector">
    <legend>{{ widgetTitle(widget.key) }}</legend>
    <label><input type="checkbox" :checked="widget.enabled !== false" @change="widget.enabled = ($event.target as HTMLInputElement).checked" /> {{ vt('Показывать виджет') }}</label>
    <label v-if="!widget.frame && metrics">{{ vt('Размер') }}
      <input type="range" :min="minWidgetScale" :max="scaleLimit(metrics)" step="any"
        :disabled="widget.locked" :value="widget.scale ?? 1" @input="setScale(widget, ($event.target as HTMLInputElement).valueAsNumber)" />
      <output>{{ round(Math.min(percent, scaleLimit(metrics) * 100)) }}%</output>
    </label>
    <details v-if="metrics && box" class="widget-geometry" open>
      <summary>{{ vt('Размер и положение') }}</summary>
      <label><input type="checkbox" v-model="widget.locked" /> {{ vt('Закрепить виджет') }}</label>
      <label><input type="checkbox" :checked="!widget.frame" :disabled="widget.locked"
        @change="proportions(widget, metrics, ($event.target as HTMLInputElement).checked)" /> {{ vt('Сохранять пропорции') }}</label>
      <label v-if="!widget.frame">{{ vt('Масштаб, %') }}
        <input type="number" :min="minWidgetScale * 100" :max="maxWidgetScale * 100" step="any"
          :value="percent" :disabled="widget.locked" @change="commit($event, 'scale')"
          @keydown.enter.prevent="($event.target as HTMLInputElement).blur()" />
      </label>
      <div class="dimensions">
        <label v-for="(label, field) in fields" :key="field">{{ vt(label) }}
          <input type="number" step="any" :min="field === 'x' || field === 'y' ? 0 : 1"
            :max="field === 'x' ? metrics.area.width - box.width : field === 'y' ? metrics.area.height - box.height : metrics.area[field]"
            :value="round(box[field])" :disabled="widget.locked" @change="commit($event, field)"
            @keydown.enter.prevent="($event.target as HTMLInputElement).blur()" />
        </label>
      </div>
      <div class="fit-widget">
        <button type="button" :disabled="widget.locked" @click="fit(widget, metrics, 'width')">{{ vt('Во всю ширину') }}</button>
        <button type="button" :disabled="widget.locked" @click="fit(widget, metrics, 'height')">{{ vt('Во всю высоту') }}</button>
        <button type="button" :disabled="widget.locked" @click="fit(widget, metrics, 'screen')">{{ vt('На весь экран') }}</button>
      </div>
      <label :title="vt('Перетаскивайте с Alt, чтобы временно отключить привязку.')">
        <input type="checkbox" v-model="snap" /> {{ vt('Привязка') }}
      </label>
    </details>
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
    <template v-if="instrument || widget.dashboard">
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
    </template>
  </fieldset>
</template>

<style scoped>
.widget-geometry { border-block: 1px solid var(--border); padding-block: 7px; }
.widget-geometry summary { font-weight: 600; cursor: pointer; }
.widget-geometry input[type=number] { width: 78px; min-width: 0; padding: 5px 6px; font-variant-numeric: tabular-nums; }
.dimensions, .fit-widget { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 5px; }
.dimensions label { display: grid; gap: 3px; margin: 0; color: var(--muted); font-size: 12px; }
.dimensions label input[type=number] { width: 100%; }
.fit-widget { margin: 8px 0; }
.fit-widget button { padding: 5px 2px; font-size: 12px; line-height: 1.2; }
.fit-widget button:last-child { grid-column: 1 / -1; }
</style>
