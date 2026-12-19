<script setup lang="ts">
import { computed } from 'vue'
import { vt } from '../i18n'
import type { Options } from './addons'
import appearance from './appearance.json'

const props = defineProps<{ options: Options; name: 'tcBorderColor' | 'absBorderColor' }>()
const presets = [
  '#ff435b', appearance.absBorderColor.default, '#d6fd50', appearance.tcBorderColor.default,
  '#41e4ff', '#618eff', '#ac85ff', '#ff6aca', '#ffffff',
]
const setting = computed(() => appearance[props.name])
const selected = computed(() => String(props.options[props.name] ?? setting.value.default).toLowerCase())
</script>

<template>
  <div class="palette" role="group" :aria-label="vt(setting.label)">
    <div class="swatches">
      <button v-for="color in presets" :key="color" type="button" :style="{ backgroundColor: color }"
        :aria-pressed="selected === color" :aria-label="color" :title="color.toUpperCase()"
        @click="options[name] = color" />
    </div>
    <span class="custom" :title="vt('Выбрать свой цвет')">
      <i :style="{ backgroundColor: selected }"></i>{{ selected.toUpperCase() }}
      <input type="color" :aria-label="vt('Выбрать свой цвет')" :value="selected"
        @input="options[name] = ($event.target as HTMLInputElement).value" />
    </span>
    <button class="text-btn reset" type="button" :title="vt('Сбросить цвет')" :aria-label="vt('Сбросить цвет')"
      @click="delete options[name]">↺</button>
  </div>
</template>

<style scoped>
.palette { display: flex; align-items: center; flex-wrap: wrap; gap: 7px; margin: 6px 0 2px; }
.swatches { display: grid; grid-template-columns: repeat(9, 1fr); gap: 6px; flex: 1 1 180px; padding: 0 3px; }
.swatches button { position: relative; height: 20px; border: 0; border-radius: 5px; padding: 0; }
.swatches button:hover { box-shadow: 0 0 0 2px #ffffff80; }
.swatches button[aria-pressed=true] { box-shadow: 0 0 0 2px var(--bg), 0 0 0 3px white; }
.swatches button[aria-pressed=true]::after {
  content: ''; position: absolute; left: 50%; top: 45%; width: 4px; height: 8px;
  border: solid #101519; border-width: 0 2px 2px 0; transform: translate(-50%, -50%) rotate(45deg);
}
.custom {
  position: relative; display: flex; align-items: center; gap: 6px; padding: 4px 6px;
  font: 12px var(--mono); background: var(--chrome-field); border: 1px solid var(--border); border-radius: 5px;
}
.custom i { width: 13px; height: 13px; border-radius: 3px; box-shadow: inset 0 0 0 1px #ffffff38; }
.custom:hover, .custom:focus-within { border-color: var(--lime); }
.custom input[type=color] { position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; }
.palette .reset { font-size: 19px; line-height: 1; width: 23px; height: 24px; }
</style>
