<script setup lang="ts">
import { vt, locale, type Locale } from './i18n'
import { Channel, invoke } from '@tauri-apps/api/core'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { action, config, native, persist } from './bridge'
import { copy } from './model'
import { bindingConflict, defaultPageBindings, keyBinding, pageActions, type PageBinding, type PageBindings, type WheelButton } from './page-bindings'

const props = defineProps<{ disabled: boolean }>()
const editorKey = ref('')
const visibilityKey = ref('')
const bindings = ref<PageBindings>(copy(defaultPageBindings))
const recording = ref(-1)
const hint = ref('')
let timer: number | undefined
let generation = 0
const conflict = computed(() => bindingConflict(bindings.value, editorKey.value, visibilityKey.value))

function describe(binding: PageBinding) {
  if (!binding) return vt('Не назначено')
  if (typeof binding === 'string') return binding.replace(/Key([A-Z])$/, '$1').replace(/Digit(\d)$/, '$1')
  return binding.name + ' · ' + vt('Кнопка') + ' ' + binding.button
}
function stopRecording(message = '') {
  if (native && recording.value >= 0) void action(() => invoke('cancel_capture'))
  generation++
  recording.value = -1
  hint.value = message
  window.clearTimeout(timer)
}
function record(index: number) {
  if (recording.value === index) return stopRecording()
  stopRecording()
  recording.value = index
  timer = window.setTimeout(() => stopRecording('Нет нажатия. Попробуйте ещё раз.'), 12000)
  if (!native) return
  const ticket = generation
  const channel = new Channel<{ Ok: WheelButton } | { Err: string }>()
  channel.onmessage = result => {
    if (ticket !== generation) return
    if ('Err' in result) return stopRecording(result.Err)
    bindings.value[index] = result.Ok
    stopRecording()
  }
  void action(() => invoke('capture_button', { channel }))
}
function assign(event: KeyboardEvent) {
  if (recording.value < 0 || event.key === 'Tab') return
  event.preventDefault()
  if (event.repeat || ['Control', 'Alt', 'Shift'].includes(event.key)) return
  if (event.key === 'Escape') return stopRecording()
  const key = keyBinding(event)
  if (!key) return stopRecording('Выберите другую клавишу.')
  bindings.value[recording.value] = key
  stopRecording()
}
onBeforeUnmount(() => stopRecording())
const language = ref<Locale>(locale.value)
const units = ref(copy(config.value.units))
const autostart = ref(false)
const autoReady = ref(false)
const busy = ref(false)
watch(config, (value) => {
  stopRecording()
  bindings.value = copy(value.pageBindings ?? defaultPageBindings)
  editorKey.value = value.shortcut
  visibilityKey.value = value.visibilityShortcut
  units.value = copy(value.units)
  language.value = value.locale ?? locale.value
}, { immediate: true })
const dirty = computed(() => editorKey.value.trim() !== config.value.shortcut ||
  JSON.stringify(bindings.value) !== JSON.stringify(config.value.pageBindings ?? defaultPageBindings) ||
  visibilityKey.value.trim() !== config.value.visibilityShortcut ||
  units.value.speed !== config.value.units.speed ||
  units.value.pressure !== config.value.units.pressure ||
  units.value.temperature !== config.value.units.temperature || language.value !== locale.value)

async function save() {
  const draft = copy(config.value)
  draft.shortcut = editorKey.value.trim()
  draft.visibilityShortcut = visibilityKey.value.trim()
  draft.pageBindings = copy(bindings.value)
  draft.units = copy(units.value)
  draft.locale = language.value
  busy.value = true
  try {
    await persist(draft)
  } finally {
    busy.value = false
  }
}
async function toggleAutostart() {
  autoReady.value = false
  try {
    autostart.value = await invoke<boolean>('set_autostart', { enabled: !autostart.value })
  } finally {
    autoReady.value = true
  }
}
onMounted(() => {
  if (native) void action(async () => {
    autostart.value = await invoke<boolean>('get_autostart')
    autoReady.value = true
  })
})
</script>

<template>
  <section class="panel details-panel desktop-settings">
    <header class="panel-head"><h2>{{ vt('Управление') }}</h2></header>
    <form class="settings-form" @submit.prevent="action(save)">
      <div class="setting-row">
        <label for="language">{{ vt('Язык') }}</label>
        <select id="language" v-model="language"><option value="ru">Русский</option><option value="en">English</option></select>
      </div>
      <div class="setting-row">
        <label for="editor-key">{{ vt('Горячая клавиша редактора') }}</label>
        <input id="editor-key" v-model="editorKey" maxlength="80" required />
      </div>
      <div class="setting-row">
        <label for="hud-key">{{ vt('Горячая клавиша показа HUD') }}</label>
        <input id="hud-key" v-model="visibilityKey" maxlength="80" required />
      </div>
      <section class="page-bindings">
        <h3>{{ vt('Кнопки листания') }}</h3>
        <p class="helper">{{ vt(native ? 'Выберите действие и нажмите клавишу или кнопку руля или геймпада.' : 'Выберите действие и нажмите клавишу.') }}</p>
        <div v-for="(label, i) in pageActions" :key="label" class="binding-row">
          <label :for="'page-key-' + i">{{ vt(label) }}</label>
          <button :id="'page-key-' + i" type="button" class="binding-key" :aria-pressed="recording === i"
            :title="describe(bindings[i])" @click="record(i)" @keydown="assign" @blur="recording === i && stopRecording()">
            {{ recording === i ? vt('Нажмите кнопку…') : describe(bindings[i]) }}
          </button>
          <button type="button" class="text-btn" :disabled="!bindings[i]" :aria-label="vt('Снять назначение') + ' · ' + vt(label)"
            @click="bindings[i] = null">×</button>
        </div>
        <p v-if="conflict" role="alert" class="error">{{ vt('Эта кнопка уже назначена. Выберите другую.') }}</p>
        <p v-else-if="hint" role="status" class="helper">{{ vt(hint) }}</p>
        <p v-else-if="recording >= 0" role="status" class="helper">{{ vt('Esc отменяет назначение.') }}</p>
        <button type="button" class="text-btn" @click="bindings = copy(defaultPageBindings)">{{ vt('Вернуть PageUp и PageDown') }}</button>
      </section>
      <details class="unit-settings">
        <summary>{{ vt('Единицы измерения') }}</summary>
        <div class="setting-row"><label for="speed-unit">{{ vt('Скорость') }}</label><select id="speed-unit" v-model="units.speed"><option value="kmh">{{ vt('км/ч') }}</option><option value="mph">{{ vt('миль/ч') }}</option></select></div>
        <div class="setting-row"><label for="pressure-unit">{{ vt('Давление') }}</label><select id="pressure-unit" v-model="units.pressure"><option value="psi">psi</option><option value="kpa">{{ vt('кПа') }}</option></select></div>
        <div class="setting-row"><label for="temperature-unit">{{ vt('Температура') }}</label><select id="temperature-unit" v-model="units.temperature"><option value="c">°C</option><option value="f">°F</option></select></div>
      </details>
      <button class="primary" :disabled="props.disabled || busy || !dirty || conflict || recording >= 0 || !editorKey.trim() || !visibilityKey.trim()">{{ vt('Сохранить настройки') }}</button>
    </form>
  </section>
  <section v-if="native" class="panel details-panel desktop-settings">
    <header class="panel-head"><h2>Windows</h2></header>
    <div class="settings-form">
      <div class="setting-row">
        <label id="autostart-label">{{ vt('Запускать при входе в Windows') }}</label>
        <button class="switch" type="button" role="switch" aria-labelledby="autostart-label"
          :aria-checked="autostart" :disabled="!autoReady" @click="action(toggleAutostart)"><i /></button>
      </div>
      <p class="helper">{{ vt('При автозапуске Ovelair открывается в системном трее.') }}</p>
    </div>
  </section>
</template>

<style scoped>
.page-bindings { border-top: 1px solid var(--border); padding-top: 14px; margin-top: 14px; }
.page-bindings h3 { font-size: 15px; }
.page-bindings p { margin: 6px 0 10px; }
.binding-row { display: grid; grid-template-columns: 1fr minmax(140px, 42%) 25px; align-items: center; gap: 7px; margin-bottom: 7px; }
.binding-row .text-btn { font-size: 18px; }
.binding-key { text-overflow: ellipsis; white-space: nowrap; overflow: hidden; font-family: var(--mono); font-size: 13px; }
.binding-key[aria-pressed=true] { border-color: var(--lime); color: var(--lime); }
</style>
