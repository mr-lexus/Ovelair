<script setup lang="ts">
import { Channel, invoke } from '@tauri-apps/api/core'
import { computed, onBeforeUnmount, ref, watchEffect } from 'vue'
import { action, config, native } from './bridge'
import { vt } from './i18n'
import { mobileProfiles, mobileStatus } from './mobile'
import { copy, type Config } from './model'
import { widgetTitle } from './layout-presets'
import { isCockpit } from './widgets/catalog'
import {
  bindingConflict, bindingId, defaultPageBindings, keyBinding, pageActions,
  type PageBinding, type PageBindings, type WheelButton,
} from './page-bindings'
import { sameTarget, swipeConflict, unionTargets, validPageRoutes, type PageRoute, type PageTarget } from './page-routes'

const props = defineProps<{ editorKey: string; visibilityKey: string }>()
const bindings = defineModel<PageBindings>('bindings', { required: true })
const routes = defineModel<PageRoute[]>('routes', { required: true })
const blocked = defineModel<boolean>('blocked', { required: true })
const CUSTOM = 2
type Draft = Omit<PageRoute, 'binding'> & { binding: PageBinding; slot: number; index: number }
const draft = ref<Draft>()
const custom = computed(() => draft.value?.slot === CUSTOM)
const devices = computed(() => [
  { id: 'desktop', name: vt('ПК'), profile: config.value, connected: true },
  ...mobileStatus.value.devices.map(device => ({
    ...device, profile: mobileProfiles.value[device.id]?.profile,
    connected: mobileStatus.value.connections.some(c => c.id === device.id),
  })),
])
type Profile = Pick<Config, 'layouts' | 'activeLayoutId'>
function panels(device: string, profile?: Profile) {
  return Object.entries(profile?.layouts ?? {}).flatMap(([layout, value]) =>
    (value.extras ?? []).flatMap((w, index) => !isCockpit(w.key) ? [] : [{
      target: { device, layout, widget: w.id },
      label: value.name + ' · ' + (index + 1) + '. ' + widgetTitle(w.key) +
        (w.enabled === false ? ' (' + vt('Скрыто') + ')' : ''),
    }]))
}
const screens = computed(() => devices.value.map(d => ({
  ...d, name: devices.value.filter(other => other.name === d.name).length > 1 ?
    d.name + ' · ' + d.id.slice(0, 6) : d.name,
  panels: panels(d.id, d.profile),
})))

function targetName(t: PageTarget) {
  const d = screens.value.find(d => d.id === t.device)
  const panel = t.widget ? d?.panels.find(p => sameTarget(p.target, t))?.label : vt('Все панели активной раскладки')
  return (d?.name ?? t.device.slice(0, 8)) + ' · ' + (panel ?? vt('Недоступно'))
}
function direction(step: number) {
  return vt(step === 1 ? 'Вперёд' : 'Назад')
}
function selected(t: PageTarget) {
  return draft.value?.targets.some(existing => sameTarget(existing, t)) ?? false
}
function toggle(t: PageTarget) {
  const item = draft.value
  if (!item) return
  if (selected(t)) item.targets = item.targets.filter(existing => !sameTarget(existing, t))
  else item.targets.push(t)
  if (!canSwipe.value) item.swipe = false
}
function edit(index = -1) {
  const original = routes.value[index]
  draft.value = {
    index, slot: CUSTOM, binding: null, step: 1, sync: false, swipe: false, targets: [],
    ...(original ? copy(original) : {}),
  }
}
function captured(slot: number, binding: NonNullable<PageBinding>) {
  if (slot === CUSTOM) {
    if (draft.value) draft.value.binding = binding
    return
  }
  draft.value = { slot, binding, index: -1, step: slot === 0 ? -1 : 1, targets: [], sync: false, swipe: false }
  if (!occupied.value && !reserved.value) apply()
}
const reserved = computed(() => {
  const key = bindingId(draft.value?.binding ?? null)
  if (!key) return
  if (key === bindingId(props.editorKey)) return vt('Горячая клавиша редактора')
  if (key === bindingId(props.visibilityKey)) return vt('Горячая клавиша показа HUD')
})
const occupied = computed(() => {
  const item = draft.value
  if (!item?.binding) return
  const key = bindingId(item.binding)
  const slot = bindings.value.findIndex((b, i) => i !== item.slot && bindingId(b) === key)
  if (slot >= 0) return { slot, index: -1, step: slot === 0 ? -1 : 1, targets: [] as PageTarget[] }
  const index = routes.value.findIndex((r, i) => i !== item.index && bindingId(r.binding) === key)
  if (index >= 0) return { slot: CUSTOM, index, ...routes.value[index] }
})
const canSwipe = computed(() => draft.value?.targets.some((t, _, all) =>
  t.device !== 'desktop' && (!t.widget || all.length > 1)))
const valid = computed(() => !bindingConflict(bindings.value, props.editorKey, props.visibilityKey) &&
  validPageRoutes(routes.value, bindings.value, props.editorKey, props.visibilityKey))

function proposal(merge: boolean) {
  const item = draft.value
  const other = occupied.value
  if (!item?.binding || reserved.value || (item.slot === CUSTOM && !item.targets.length) ||
    (merge && (!other || item.step !== other.step))) return
  const keys = copy(bindings.value)
  const next = routes.value.filter((_, i) => i !== item.index && i !== other?.index)
  if (other && other.slot !== CUSTOM) keys[other.slot] = null
  if (item.slot !== CUSTOM) keys[item.slot] = item.binding
  else {
    const { binding, step, sync, swipe } = item
    const combined = merge && other ?
      unionTargets(other.targets.length ? other.targets : devices.value.map(d => ({ device: d.id })), item.targets) :
      item.targets
    const previous = merge && other ? routes.value[other.index] : undefined
    next.push({ binding, step, targets: combined, sync: previous?.sync || sync, swipe: previous?.swipe || swipe })
  }
  return { keys, next }
}
const proposed = computed(() => proposal(false))
const merged = computed(() => proposal(true))
const swipeError = computed(() => proposed.value && swipeConflict(proposed.value.next))
function apply(merge = false) {
  const result = merge ? merged.value : proposed.value
  if (!result || swipeConflict(result.next)) return
  bindings.value = result.keys
  routes.value = result.next
  draft.value = undefined
}
const recording = ref(-1)
watchEffect(() => { blocked.value = !!draft.value || recording.value >= 0 || !valid.value })
const hint = ref('')
let timer: number | undefined
let generation = 0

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
    captured(index, result.Ok)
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
  captured(recording.value, key)
  stopRecording()
}
onBeforeUnmount(() => stopRecording())
</script>

<template>
  <section class="page-bindings">
    <h3>{{ vt('Кнопки листания') }}</h3>
    <p class="helper">{{ vt(native ? 'Выберите действие и нажмите клавишу или кнопку руля или геймпада.' : 'Выберите действие и нажмите клавишу.') }}</p>
    <p class="helper">{{ vt('Общие кнопки листают все подключённые экраны.') }}</p>
    <div v-for="(label, i) in pageActions" :key="label" class="binding-row">
      <label :for="'page-key-' + i">{{ vt(label) }}</label>
      <button :id="'page-key-' + i" type="button" class="binding-key" :aria-pressed="recording === i" :disabled="custom"
        :title="describe(bindings[i])" @click="record(i)" @keydown="assign" @blur="recording === i && stopRecording()">
        {{ recording === i ? vt('Нажмите кнопку…') : describe(bindings[i]) }}
      </button>
      <button type="button" class="text-btn" :disabled="custom || !bindings[i]" :aria-label="vt('Снять назначение') + ' · ' + vt(label)"
        @click="bindings[i] = null; draft = undefined">×</button>
    </div>
    <button type="button" class="text-btn" :disabled="custom" @click="bindings = copy(defaultPageBindings); draft = undefined">{{ vt('Вернуть PageUp и PageDown') }}</button>
    <h3 class="subhead">{{ vt('Назначения для панелей') }}</h3>
    <div v-for="(route, i) in routes" :key="i" class="assignment">
      <div>
        <strong>{{ describe(route.binding) }} · {{ direction(route.step) }}</strong>
        <small v-for="(t, j) in route.targets" :key="j">{{ targetName(t) }}</small>
        <small v-if="route.sync">{{ vt('Синхронизировать по первой выбранной панели') }}</small>
        <small v-if="route.swipe">{{ vt('Свайп по выбранной панели листает всю группу') }}</small>
      </div>
      <button type="button" :disabled="!!draft" @click="edit(i)">{{ vt('Изменить') }}</button>
      <button type="button" class="text-btn" :disabled="!!draft" :aria-label="vt('Удалить назначение') + ' · ' + describe(route.binding)"
        @click="routes.splice(i, 1)">×</button>
    </div>
    <button v-if="!draft" type="button" @click="edit()">+ {{ vt('Назначить кнопку') }}</button>
    <div v-if="draft && custom" class="route-editor" role="group" :aria-label="vt('Назначение')">
      <div class="setting-row">
        <label for="route-direction">{{ vt('Направление') }}</label>
        <select id="route-direction" v-model="draft.step">
          <option :value="1">{{ direction(1) }}</option>
          <option :value="-1">{{ direction(-1) }}</option>
        </select>
      </div>
      <div class="setting-row">
        <label for="route-binding">{{ vt('Кнопка') }}</label>
        <button id="route-binding" type="button" class="binding-key" :aria-pressed="recording === CUSTOM"
          @click="record(CUSTOM)" @keydown="assign" @blur="recording === CUSTOM && stopRecording()">
          {{ recording === CUSTOM ? vt('Нажмите кнопку…') : describe(draft.binding) }}
        </button>
      </div>
      <strong>{{ vt('Устройство или панель') }}</strong>
      <p class="helper">{{ vt('Выберите панели в нужном порядке.') }}</p>
      <div class="targets">
        <fieldset v-for="screen in screens" :key="screen.id">
          <legend>{{ screen.name }} <small v-if="!screen.connected">· {{ vt('Сейчас отключено') }}</small></legend>
          <label><input type="checkbox" :checked="selected({ device: screen.id })" @change="toggle({ device: screen.id })" />
            {{ vt('Все панели активной раскладки') }}</label>
          <label v-for="p in screen.panels" :key="JSON.stringify(p.target)">
            <input type="checkbox" :checked="selected(p.target)" @change="toggle(p.target)" />{{ p.label }}
          </label>
        </fieldset>
      </div>
      <template v-if="draft.targets.length">
        <strong>{{ vt('Выбрано') }} · {{ draft.targets.length }}</strong>
        <div v-for="(t,i) in draft.targets" :key="i" class="selected-target">
          <span>{{ i + 1 }}. {{ targetName(t) }}</span>
          <button type="button" class="text-btn" :aria-label="vt('Удалить назначение') + ' · ' + targetName(t)" @click="toggle(t)">×</button>
        </div>
        <label v-if="draft.targets.length > 1 || !draft.targets[0].widget">
          <input type="checkbox" v-model="draft.sync" />{{ vt('Синхронизировать по первой выбранной панели') }}
        </label>
        <label v-if="canSwipe">
          <input type="checkbox" v-model="draft.swipe" />{{ vt('Свайп по выбранной панели листает всю группу') }}
        </label>
      </template>
    </div>
    <p v-if="hint" role="status" class="helper">{{ vt(hint) }}</p>
    <p v-if="recording >= 0" role="status" class="helper">{{ vt('Esc отменяет назначение.') }}</p>
    <p v-if="reserved" role="alert" class="error">{{ vt('Эта кнопка уже назначена системной команде.') }} {{ reserved }}</p>
    <div v-else-if="occupied && draft" class="collision" role="alert">
      <strong>{{ describe(draft.binding) }} · {{ vt('Кнопка уже назначена') }}</strong>
      <p>{{ direction(occupied.step) }} · {{ occupied.targets.length ? occupied.targets.map(targetName).join(' / ') : vt('Все экраны') }}</p>
    </div>
    <p v-else-if="!valid" role="alert" class="error">{{ vt('Эта кнопка уже назначена. Выберите другую.') }}</p>
    <p v-if="swipeError" role="alert" class="error">{{ vt('Свайп уже назначен другой группе.') }}</p>
    <div v-if="draft" class="commands">
      <button v-if="occupied && draft.step === occupied.step" type="button" :disabled="!merged || swipeConflict(merged.next)" @click="apply(true)">{{ vt('Добавить в группу') }}</button>
      <button v-if="!reserved" type="button" :disabled="!proposed || !!swipeError" @click="apply()">{{ vt(occupied ? 'Переназначить' : 'Применить') }}</button>
      <button type="button" class="text-btn" @click="draft = undefined">{{ vt('Отмена') }}</button>
    </div>
    <p v-if="draft || routes.length" class="helper">{{ vt('Назначение применится после сохранения настроек.') }}</p>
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

.subhead { margin: 18px 0 10px; }
.assignment, .selected-target, .commands { display: flex; align-items: center; gap: 8px; margin: 8px 0; }
.assignment > div, .selected-target span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
.assignment small { display: block; color: var(--muted); line-height: 1.5; }
.assignment .text-btn, .selected-target .text-btn { font-size: 18px; }
.commands { flex-wrap: wrap; }
.route-editor { padding: 14px; border: 1px solid var(--border); border-radius: 7px; }
.route-editor .binding-key { min-width: 160px; max-width: 70%; }
.route-editor label { display: flex; align-items: center; gap: 8px; margin-block: 6px; }
.route-editor input { flex-shrink: 0; }
.targets { max-height: 230px; overflow-y: auto; margin: 10px 0; }
.targets fieldset { margin: 0 0 10px; padding: 6px 12px; border: 1px solid var(--border); border-radius: 6px; }
.targets legend { padding: 0 5px; font-weight: 600; color: var(--lime); }
.targets legend small { color: var(--muted); }
.collision { margin-top: 12px; color: #ffca85; }
</style>
