<script setup lang="ts">
import { vt, locale } from '../i18n'
import { computed } from 'vue'
import { showTitle } from './catalog'
import { displayWidgets, frame } from '../bridge'
import type { Options } from './addons'
import type { Extra, HudTheme } from '../model'
import WidgetAppearance from './WidgetAppearance.vue'
import WheelThresholds from './WheelThresholds.vue'

const props = defineProps<{ widgetKey: string; options: Options; widget?: Extra; panel?: Extra; theme?: HudTheme }>()
const entry = computed(() => displayWidgets.value.get(props.widgetKey))
const sideLights = computed(() => props.widgetKey === 'understeer')
const settings = computed(() => (entry.value?.settings ?? []).filter(s => !props.panel || s.key !== 'span'))

function changeLabels(event: Event) {
  props.options.showTitle = showTitle(props.widgetKey, props.options)
  props.options.labels = (event.target as HTMLInputElement).checked
}
</script>

<template>
  <label v-if="!sideLights"><input type="checkbox" :checked="showTitle(widgetKey, options)"
    @change="options.showTitle = ($event.target as HTMLInputElement).checked" /> {{ vt('Показывать заголовок') }}</label>
  <label v-if="!entry || entry.appearance?.includes('labels')"><input type="checkbox" :checked="Boolean(options.labels ?? (widgetKey !== 'radar'))" @change="changeLabels" /> {{ vt(widgetKey === 'radar' ? 'Показывать дистанцию' : 'Показывать подписи') }}</label>
  <WidgetAppearance v-if="entry && !sideLights" :entry="entry" :options="options" :widget="widget" :panel="panel" :theme="theme" />
  <template v-if="['pit-entry','corner-notes','speed-trap'].includes(widgetKey)">
    <label>{{ locale === 'en' ? 'Track and layout' : 'Трасса и конфигурация' }}
      <input v-model.trim="options.circuit" type="text" maxlength="128" placeholder="Valle Marina" />
    </label>
    <button v-if="frame.telemetry.sample?.race?.trackName" @click="options.circuit = frame.telemetry.sample.race.trackName">{{ frame.telemetry.sample.race.trackName }}</button>
    <template v-if="widgetKey === 'corner-notes'">
      <label>{{ locale === 'en' ? 'Corner' : 'Поворот' }} <input v-model.trim="options.corner" maxlength="20" /></label>
      <label>{{ locale === 'en' ? 'Note' : 'Заметка' }} <input v-model.trim="options.note" maxlength="42" /></label>
    </template>
  </template>
  <WheelThresholds v-if="panel && ['pressure', 'tyre-temp', 'brake-temp'].includes(widgetKey)"
    :options="options" :field="widgetKey" />
  <details v-else-if="settings.length" :open="!!panel">
    <summary>{{ vt('Дополнительные настройки') }}</summary>
    <template v-for="setting in settings" :key="setting.key">
      <label v-if="setting.type === 'boolean'">
        <input type="checkbox" :checked="Boolean(options[setting.key] ?? setting.default)"
          @change="options[setting.key] = ($event.target as HTMLInputElement).checked" /> {{ vt(setting.label) }}
      </label>
      <label v-else-if="setting.type === 'select'">{{ vt(setting.label) }}
        <select :value="String(options[setting.key] ?? setting.default)"
          @change="options[setting.key] = ($event.target as HTMLSelectElement).value">
          <option v-for="choice in setting.choices" :key="choice.value" :value="choice.value">{{ vt(choice.label) }}</option>
        </select>
      </label>
      <label v-else>{{ vt(setting.label) }}
        <input type="number" :min="setting.min" :max="setting.max" :step="setting.step"
          :value="Number(options[setting.key] ?? setting.default)"
          @change="options[setting.key] = ($event.target as HTMLInputElement).validity.valid && Number.isFinite(($event.target as HTMLInputElement).valueAsNumber) ? ($event.target as HTMLInputElement).valueAsNumber : setting.default" />
      </label>
    </template>
  </details>
</template>
