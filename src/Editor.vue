<script setup lang="ts">
import { hudLanguage, vt, translatedError } from './i18n'
import { computed, provide, ref, nextTick, onMounted, onBeforeUnmount, watch } from 'vue'
import {
  config,
  revision,
  frame,
  persist,
  closeEditor as closeDesktopEditor,
  action,
  error,
} from './bridge'
import {
  activeLayout,
  guideMode,
  copy,
  activeView,
  activeGuideLayout,
  guidePresets,
  setGuidePreset,
  removeGuidePreset,
  ensureView,
  newGuide,
  compatible,
  move,
  splitAssist,
  joinAssist,
  type GuidePreset,
  type Point,
  type Signal,
  type Widget,
} from './model'
import { addWidget, widgetTitle } from './layout-presets'
import { cockpitSample, previewData } from './widgets/demo'
import { registry } from './widgets/registry'
import Scene from './Scene.vue'
import WidgetSettings from './widgets/WidgetSettings.vue'
import DashboardSettings from './widgets/DashboardSettings.vue'
import CockpitPages from './widgets/CockpitPages.vue'
import { isCockpit, overviewPage, widgetByKey } from './widgets/catalog'
import Catalog from './Catalog.vue'
import WidgetPreview from './WidgetPreview.vue'
import { guideHelp } from './guide-help'
import { editorConfig, mobileProfile, withLayout } from './mobile-model'
import { mobileEditing, mobileSaved, mobileStatus, previewMobile, saveMobile, screen } from './mobile'
import { place, widgetBox, type Metrics } from './widget-geometry'
const props = defineProps<{ offline?: boolean; initial?: string; templateKey?: string; mobile?: boolean }>()
const canvas = ref<HTMLElement>()
const metrics = ref<Metrics>()
const snap = ref(true)
const session = props.mobile ? mobileSaved.value : undefined
const draft = ref(copy(session ? editorConfig(session.profile) : config.value)),
  base = session?.revision ?? revision.value
const hudLayout = computed(() => activeLayout(draft.value))
const conflict = computed(() => props.mobile && mobileSaved.value?.revision !== base)
const aspect = computed(() => props.mobile ? screen.value.width / screen.value.height : frame.value.aspect)
const referenceWidth = computed(() => props.mobile ? screen.value.width : props.offline ? frame.value.viewportWidth ?? 1920 : undefined)
const activeCar = frame.value.demo ? 'demo_gt3' : frame.value.telemetry.carModel
const car = props.offline ? '' : activeCar
const firstWidget = () => hudLayout.value.extras?.[0]?.id ||
  (hudLayout.value.assistEnabled !== false ? hudLayout.value.widgets[0].id : '')
const selected = ref(props.templateKey ? addWidget(hudLayout.value, props.templateKey) : props.initial || firstWidget()),
  handle = ref<'body' | 'at' | 'end'>('body')
const view = computed(() => activeView(draft.value, car)),
  profile = computed(() => draft.value.cars[car])
const preset = computed(() => guideMode(hudLayout.value, view.value))
const layout = computed(() => activeGuideLayout(view.value, preset.value))
const widgets = computed<Widget[]>(() => [
  ...(hudLayout.value.assistEnabled !== false || hudLayout.value.widgets.some(w => w.id === selected.value) ? hudLayout.value.widgets : []),
  ...(hudLayout.value.extras ?? []),
  ...(layout.value?.widgets ?? []),
])
const widget = computed(() =>
  widgets.value.find((w) => w.id === selected.value),
)
const previewSignal = ref<Signal>('tcActive')
const demo = computed(() => widget.value?.type === 'extra' && (isCockpit(widget.value.key) || widget.value.dashboard)
  ? cockpitSample(widget.value.options, previewSignal.value) : previewData())
const name = ref(''),
  opposite = ref(false),
  busy = ref(false)
const calibrationNotice = ref('')
const catalogDialog = ref<HTMLDialogElement>()
const catalogOpen = ref(false)
const section = ref<'properties' | 'calibration'>(props.offline ? 'properties' : 'calibration')
const collapsed = ref(false)
const objectDrawer = ref(false)
const building = ref(!!props.templateKey)
const buildHeading = ref<HTMLElement>()
const previewError = ref('')
let timer = 0
let previewTask = Promise.resolve()
if (props.mobile) {
  provide(hudLanguage, computed(() => draft.value.locale!))
  // Keep one in-flight request and coalesce drag/slider updates to the latest draft.
  let pending = false
  function schedule() {
    if (busy.value || conflict.value || !mobileStatus.value.connected || timer) return
    timer = window.setTimeout(() => {
      previewTask = previewMobile(mobileProfile(draft.value))
        .then(() => { previewError.value = '' })
        .catch(e => { previewError.value = translatedError(e) })
        .finally(() => {
          timer = 0
          if (pending) { pending = false; schedule() }
        })
    }, 80)
  }
  watch([hudLayout, () => mobileStatus.value.connected?.id, conflict], () => {
    if (!mobileStatus.value.connected || conflict.value) {
      clearTimeout(timer)
      timer = 0
      pending = false
    } else if (timer) pending = true
    else schedule()
  }, { deep: true, immediate: true })
}

function showCatalog() {
  catalogOpen.value = true
  catalogDialog.value?.showModal()
}
function openBuilder() {
  building.value = true
  void nextTick(() => buildHeading.value?.focus())
}
function selectFromList(id: string) {
  select(id)
  objectDrawer.value = false
}
function addFromCatalog(key: string) {
  const id = addWidget(hudLayout.value, key)
  if (id) select(id)
  else section.value = 'calibration'
  objectDrawer.value = false
  catalogDialog.value?.close()
}
function select(id: string, h: 'body' | 'at' | 'end' = 'body') {
  selected.value = id
  handle.value = h
  building.value = false
  section.value = widgets.value.find((entry) => entry.id === id)?.type === 'guide' ? 'calibration' : 'properties'
}
function drag(id: string, delta: Point, h: 'body' | 'at' | 'end') {
  const w = widgets.value.find((w) => w.id === id)
  if (w) move(w, delta, h)
}
function calibrate(newName?: string) {
  if (!car) return
  const title = (newName ?? profile.value?.active ?? 'Кокпит').trim()
  if (newName && profile.value && Object.hasOwn(profile.value.views, title))
    throw Error('Вид с таким именем уже существует.')
  const v = ensureView(draft.value, car, title, frame.value.aspect)
  const mode = preset.value === 'off' ? 'markers' : preset.value
  applyPreset(v, mode)
  select(activeGuideLayout(v, mode)!.widgets[0].id)
  name.value = ''
}
function add(kind: 'point' | 'line') {
  if (!layout.value || preset.value !== 'markers') return
  const g = newGuide(kind)
  layout.value.widgets.push(g)
  select(g.id)
}
function choosePreset(e: Event) {
  calibrationNotice.value = ''
  const next = (e.target as HTMLSelectElement).value as GuidePreset
  const target = ensureView(
    draft.value,
    car,
    profile.value?.active ?? 'Кокпит',
    frame.value.aspect,
  )
  applyPreset(target, next)
  select(activeGuideLayout(target, next)?.widgets[0]?.id ?? firstWidget())
  section.value = 'calibration'
}
function applyPreset(target: NonNullable<typeof view.value>, next: GuidePreset) {
  const original = target.preset
  setGuidePreset(target, next, frame.value.aspect)
  if (hudLayout.value.guideMode !== 'car-view') {
    target.preset = original
    hudLayout.value.guideMode = next
  }
}
function group() {
  if (hudLayout.value.widgets.length === 1) splitAssist(hudLayout.value)
  else joinAssist(hudLayout.value)
  select(hudLayout.value.widgets[0].id)
  if (!props.offline) section.value = 'calibration'
}
function changeCalibration(reset: boolean) {
  const current = view.value
  const mode = preset.value
  if (!current || mode === 'off') return
  const previous = current.preset
  removeGuidePreset(current, mode)
  if (reset) {
    current.preset = previous
    applyPreset(current, mode)
  }
  else if (hudLayout.value.guideMode !== 'car-view') hudLayout.value.guideMode = 'off'
  select(
    activeGuideLayout(current, preset.value)?.widgets[0]?.id ?? firstWidget(),
  )
  section.value = 'calibration'
  calibrationNotice.value = reset
    ? 'Возвращены исходные настройки. Сохраните их или отмените изменения.'
    : 'Калибровка удалена из черновика. Сохраните изменения или отмените их.'
}
function chooseView(e: Event) {
  calibrationNotice.value = ''
  if (profile.value)
    profile.value.active = (e.target as HTMLSelectElement).value
  select(hudLayout.value.widgets[0].id)
  section.value = 'calibration'
}
function toggleMarker(e: Event) {
  if (widget.value?.type === 'guide' && preset.value === 'markers')
    widget.value.enabled = (e.target as HTMLInputElement).checked
}
function removeSelected() {
  const wasGuide = widget.value?.type === 'guide'
  if (widget.value?.type === 'extra')
    hudLayout.value.extras = hudLayout.value.extras?.filter(
      (w) => w.id !== selected.value,
    )
  if (
    widget.value?.type === 'guide' &&
    layout.value &&
    preset.value === 'markers'
  )
    layout.value.widgets = layout.value.widgets.filter(
      (w) => w.id !== selected.value,
    )
  select(wasGuide ? layout.value?.widgets[0]?.id ?? firstWidget() : firstWidget())
  if (wasGuide) section.value = 'calibration'
}
async function closeEditor() {
  if (!props.mobile) return closeDesktopEditor()
  if (busy.value) return
  busy.value = true
  clearTimeout(timer)
  await previewTask
  try { await previewMobile(null) } finally { mobileEditing.value = false }
}
async function save() {
  if (busy.value) return
  busy.value = true
  try {
    if (props.mobile) {
      const saveAsCopy = conflict.value
      clearTimeout(timer)
      timer = 0
      await previewTask
      const current = mobileSaved.value!
      const profile = saveAsCopy ? withLayout(current.profile, hudLayout.value, hudLayout.value.name.slice(0, 55) + ' ' + vt('(копия)'))
        : mobileProfile(draft.value)
      await saveMobile(profile, saveAsCopy ? current.revision : base)
      mobileEditing.value = false
      return
    }
    await persist(draft.value, base)
    await closeEditor()
  } finally {
    busy.value = false
  }
}
function key(e: KeyboardEvent) {
  if (catalogDialog.value?.open) return
  if (e.key === 'Escape') {
    e.preventDefault()
    if (building.value) { building.value = false; return }
    if (objectDrawer.value) { objectDrawer.value = false; return }
    if (!busy.value) void action(closeEditor)
    return
  }
  if (building.value ||
    !(e.target instanceof HTMLElement) ||
    (e.target as HTMLElement).closest(
      'input,select,textarea,[contenteditable=true]',
    )
  )
    return
  const step = e.shiftKey ? 10 : 1
  const width = canvas.value?.clientWidth || innerWidth
  const height = canvas.value?.clientHeight || innerHeight
  const deltas: Record<string, Point> = {
    ArrowLeft: { x: -step / width, y: 0 },
    ArrowRight: { x: step / width, y: 0 },
    ArrowUp: { x: 0, y: -step / height },
    ArrowDown: { x: 0, y: step / height },
  }
  if (deltas[e.key]) {
    e.preventDefault()
    if (widget.value?.type === 'extra' && metrics.value) {
      const box = widgetBox(widget.value, metrics.value)
      const by = deltas[e.key]
      place(widget.value, metrics.value, { x: box.x + by.x * width, y: box.y + by.y * height })
      return
    }
    drag(selected.value, deltas[e.key], handle.value)
  }
}
onMounted(() => window.addEventListener('keydown', key))
onBeforeUnmount(() => window.removeEventListener('keydown', key))
</script>
<template>
  <div class="editor" :class="{ 'offline-editor': offline, 'mobile-editor': mobile }">
    <div v-if="offline" class="editor-toolbar">
      <button type="button" class="editor-back" :disabled="busy" @click="action(closeEditor)">← {{ vt(mobile ? 'Мобильные устройства' : 'Мой HUD') }}</button>
      <h1>{{ hudLayout.name }}</h1>
      <span v-if="mobile" class="helper">{{ screen.width }} × {{ screen.height }} · {{ vt(mobileStatus.connected ? 'Предпросмотр на телефоне' : 'Без подключения') }}</span>
      <button type="button" class="object-drawer-toggle" :aria-expanded="objectDrawer" @click="objectDrawer = !objectDrawer">{{ vt('Объекты') }}</button>
    </div>
    <div class="editor-stage" :style="{ '--scene-aspect': aspect }" v-show="!offline || !building">
      <div ref="canvas" class="editor-canvas" :class="{ 'cockpit-surface': offline }">
        <Scene :widgets="widgets" :data="demo" :reference-width="referenceWidth" :units="draft.units" :theme="hudLayout.theme" :mobile="mobile"
          :reference-height="mobile ? screen.height : referenceWidth ? referenceWidth / aspect : undefined"
          :safe="mobile ? screen.safe : undefined" :edge-to-edge="hudLayout.edgeToEdge" :protect-cutout="hudLayout.protectCutout !== false"
          :snap="snap" @metrics="metrics = $event"
          :guide-grid="preset === 'grid' ? layout?.widgets : undefined"
          editing :selected="selected" @select="select" @move="drag" />
      </div>
    </div>
    <aside v-if="offline" class="editor-objects" :class="{ 'drawer-open': objectDrawer }" :aria-label="vt('Объекты')">
      <header><h2>{{ vt('Объекты') }}</h2><button class="object-drawer-toggle" @click="objectDrawer = false" :aria-label="vt('Закрыть список объектов')">×</button></header>
      <button type="button" class="primary add-widget-button" :aria-label="vt('Добавить виджет')" @click="showCatalog">+ {{ vt('Добавить виджет') }}</button>
      <ul>
        <li v-for="w in widgets" :key="w.id">
          <button type="button" :aria-pressed="w.id === selected" @click="selectFromList(w.id)">
            {{ w.type === 'extra' ? widgetTitle(w.key) : w.type === 'assist' ? w.lamps.map(l => l.signal === 'tcActive' ? 'TC' : 'ABS').join(' + ') : vt('Ориентир') }}
            <small v-if="'enabled' in w && w.enabled === false">{{ vt('Скрыт') }}</small>
            <small v-if="w.type === 'extra' && w.locked">{{ vt('Закреплён') }}</small>
          </button>
        </li>
      </ul>
      <p v-if="!widgets.length" class="helper">{{ vt('Добавьте первый виджет из библиотеки.') }}</p>
    </aside>
    <div v-if="offline && building && widget?.type === 'extra' && (widget.dashboard || isCockpit(widget.key))" class="builder-stage"
      :class="{ 'cockpit-builder': isCockpit(widget.key) }">
      <header>
        <h2 ref="buildHeading" tabindex="-1">{{ widget.dashboard ? vt('Конструктор панели') : widgetTitle(widget.key) }}</h2>
        <button type="button" @click="building = false">{{ vt('Вернуться к холсту') }}</button>
      </header>
      <WidgetPreview class="builder-preview" :widget-key="widget.key" :sample-widget="{ ...widget, frame: undefined, scale: 1 }"
        :units="draft.units" :theme="hudLayout.theme" :data="demo" :scale="2" />
      <DashboardSettings v-if="widget.dashboard" :dashboard="widget.dashboard" :options="widget.options" :panel="widget" :theme="hudLayout.theme" :editor="true" />
      <div v-else class="cockpit-options">
        <CockpitPages :accent="widget.accent ?? widgetByKey.get(widget.key)!.cockpit!" :page="Number(widget.options.page ?? overviewPage)"
          @select="widget.options.page = $event" />
        <p v-if="!mobile" class="helper">{{ vt('Выбранная страница откроется при запуске. Кнопки листания можно назначить в настройках.') }}</p>
        <WidgetSettings :widget="widget" :theme="hudLayout.theme"
          :preview-signal="previewSignal" @preview="previewSignal = $event" />
      </div>
    </div>
    <dialog ref="catalogDialog" class="detail-dialog editor-catalog" @close="catalogOpen = false" :aria-label="vt('Каталог виджетов')">
      <header class="dialog-header"><h2>{{ vt('Каталог виджетов') }}</h2>
        <button type="button" class="icon-btn" :aria-label="vt('Закрыть каталог')" @click="catalogDialog?.close()">×</button>
      </header>
      <Catalog v-if="catalogOpen" :units="draft.units" :disabled="busy" :mobile="mobile" added-key="" :error="error"
        :theme="hudLayout.theme ?? 'classic'" inline @add="addFromCatalog" />
    </dialog>
    <aside class="toolbox" :class="{ opposite, collapsed }">
      <header>
        <b>{{ offline ? vt('Параметры HUD') : vt('Редактор оверлея') }}</b>
        <div v-if="!offline" class="toolbox-window-actions">
          <button type="button" class="icon-btn" @click="opposite = !opposite"
            :title="vt('Переместить панель')" :aria-label="vt('Переместить панель')">⇄</button>
          <button type="button" class="icon-btn" :aria-expanded="!collapsed" @click="collapsed = !collapsed"
            :title="vt(collapsed ? 'Развернуть панель' : 'Свернуть панель')" :aria-label="vt(collapsed ? 'Развернуть панель' : 'Свернуть панель')">{{ collapsed ? '▾' : '▴' }}</button>
        </div>
      </header>
      <nav v-if="!mobile" v-show="!collapsed" class="inspector-tabs" :aria-label="vt('Параметры HUD')">
        <button type="button" :aria-pressed="section === 'properties'" @click="section = 'properties'">{{ vt('Параметры') }}</button>
        <button type="button" :aria-pressed="section === 'calibration'" @click="section = 'calibration'; building = false">{{ vt('Калибровка') }}</button>
      </nav>
      <div v-show="!collapsed" class="tools-body">
        <label v-if="section === 'properties'" class="theme-select">{{ vt('Тема HUD') }}
          <select :value="hudLayout.theme ?? 'classic'" @change="hudLayout.theme = ($event.target as HTMLSelectElement).value === 'gt90' ? 'gt90' : 'classic'">
            <option value="gt90">GT 90</option><option value="classic">{{ vt('Классика') }}</option>
          </select>
        </label>
        <template v-if="mobile && section === 'properties'">
          <label><input type="checkbox" v-model="hudLayout.edgeToEdge" /> {{ vt('До краёв') }}</label>
          <label v-if="hudLayout.edgeToEdge"><input type="checkbox" :checked="hudLayout.protectCutout !== false"
            @change="hudLayout.protectCutout = ($event.target as HTMLInputElement).checked" /> {{ vt('Обходить вырез камеры') }}</label>
        </template>
        <div v-if="!offline && section === 'properties'" class="live-object-controls">
          <button type="button" @click="showCatalog">{{ vt('Добавить виджет') }}</button>
          <select v-if="hudLayout.extras?.length" :aria-label="vt('Выбранный виджет')" :value="widget?.type === 'extra' ? selected : ''"
            @change="select(($event.target as HTMLSelectElement).value)">
            <option value="" disabled>{{ vt('Выбрать виджет') }}</option>
            <option v-for="w in hudLayout.extras" :key="w.id" :value="w.id">{{ widgetTitle(w.key) }}</option>
          </select>
        </div>
        <details v-if="section === 'calibration' || !widget || widget.type === 'assist'" class="editor-assists" :open="!offline">
          <summary>{{ vt('Индикаторы TC и ABS') }}</summary>
          <label><input type="checkbox" :checked="hudLayout.assistEnabled !== false"
            @change="hudLayout.assistEnabled = ($event.target as HTMLInputElement).checked" /> {{ vt('Показывать TC/ABS') }}</label>
          <div class="chips">
            <button v-for="w in hudLayout.widgets" :class="{ chosen: w.id === selected }" @click="select(w.id)" :key="w.id">
              {{ w.lamps.map(l => l.signal === 'tcActive' ? 'TC' : 'ABS').join(' + ') }}
            </button>
            <button @click="group">{{ hudLayout.widgets.length === 1 ? vt('Разделить') : vt('Объединить') }}</button>
          </div>
        </details>
        <div v-if="section === 'calibration'" class="calibration-controls">
        <div class="mini-label">{{ vt('Ориентиры машины') }}</div>
        <div v-if="!car">
          <select v-if="offline" v-model="hudLayout.guideMode" :aria-label="vt('Ориентиры раскладки')">
            <option value="car-view">{{ vt('Как в профиле машины') }}</option>
            <option v-for="(title, mode) in guidePresets" :key="mode" :value="mode">{{ vt(title) }}</option>
          </select>
          <p class="helper">{{ vt('Откройте редактор поверх ACC, чтобы откалибровать ориентиры.') }}</p>
        </div>
        <template v-else>
          <select
            :aria-label="vt('Вариант ориентиров')"
            :value="preset"
            @change="(e) => action(() => choosePreset(e))"
          >
            <option
              v-for="(title, mode) in guidePresets"
              :key="mode"
              :value="mode"
            >
              {{ vt(title) }}
            </option>
          </select>
          <p class="helper">{{ vt(guideHelp[preset].purpose) }}</p>
          <details class="guide-inline-help">
            <summary>{{ vt('Как настроить этот вариант') }}</summary>
            <ol>
              <li v-for="step in guideHelp[preset].setup" :key="step">
                {{ vt(step) }}
              </li>
            </ol>
            <p class="helper">{{ vt(guideHelp[preset].practice) }}</p>
          </details>
          <select v-if="profile" :value="profile.active" @change="chooseView">
            <option v-for="(_, k) in profile.views" :key="k" :value="k">{{ k === 'Кокпит' ? vt(k) : k }}</option>
          </select>
          <button v-if="!view || (preset !== 'off' && !layout?.widgets.length)" @click="action(() => calibrate())">
            {{ vt('Начать калибровку') }}
          </button>
          <button
            v-if="layout && !compatible(layout.aspect, frame.aspect)"
            @click="layout.aspect = frame.aspect"
          >
            {{ vt('Подтвердить новые пропорции') }}
          </button>
          <div v-if="view && preset === 'markers'" class="chips">
            <button @click="add('point')">{{ vt('+ Точка') }}</button
            ><button @click="add('line')">{{ vt('+ Отрезок') }}</button>
          </div>
          <div v-if="layout?.widgets.length" class="calibration-actions">
            <button
              class="text-btn"
              type="button"
              @click="changeCalibration(true)"
            >
              {{ vt('Сбросить калибровку') }}
            </button>
            <button
              class="text-btn danger"
              type="button"
              @click="changeCalibration(false)"
            >
              {{ vt('Удалить калибровку') }}
            </button>
          </div>
          <p v-if="calibrationNotice" class="helper" role="status">
            {{ vt(calibrationNotice) }}
          </p>
          <details>
            <summary>{{ vt('Новый вид') }}</summary>
            <form
              @submit.prevent="action(() => calibrate(name))"
              class="inline-form"
            >
              <input
                :placeholder="vt('Название вида')"
                :aria-label="vt('Название вида')"
                v-model="name"
                maxlength="80"
                required
              /><button :disabled="!name.trim()">{{ vt('Создать') }}</button>
            </form>
          </details>
        </template>
        </div>
        <template v-if="(section === 'properties' && widget?.type !== 'guide') || (section === 'calibration' && widget?.type === 'guide')">
        <template v-if="widget?.type === 'extra'">
          <WidgetSettings v-if="!offline || !building || !isCockpit(widget.key)" :widget="widget" :key="widget.id" :theme="hudLayout.theme"
            :metrics="!building ? metrics : undefined" v-model:snap="snap"
            :preview-signal="previewSignal" @preview="previewSignal = $event" />
            <button v-if="widget.dashboard" type="button" class="builder-launch" @click="openBuilder">{{ vt('Открыть конструктор') }}</button>
            <button v-else-if="offline && isCockpit(widget.key)" type="button" class="builder-launch" @click="openBuilder">{{ vt('Страницы панели') }}</button>
          <button class="text-btn danger" @click="removeSelected">{{ vt('Удалить виджет') }}</button>
        </template>
        <component
          v-else-if="widget && (widget.type === 'guide' || section === 'properties')"
          :is="registry[widget.type].settings"
          :widget="widget"
          v-bind="widget.type === 'guide' ? { preset } : {}"
          :key="widget.id"
        />
        <div
          v-if="widget?.type === 'guide' && preset === 'markers'"
          class="calibration-actions"
        >
          <label>
            <input
              type="checkbox"
              :checked="widget.enabled !== false"
              @change="toggleMarker"
            />
            {{ vt('Показывать в заезде') }}
          </label>
          <button class="text-btn danger" @click="removeSelected">
            {{ vt('Удалить ориентир') }}
          </button>
        </div>
        </template>
        <DashboardSettings v-if="!offline && building && widget?.type === 'extra' && widget.dashboard" :dashboard="widget.dashboard" :options="widget.options" :panel="widget" :theme="hudLayout.theme" />
        <p v-if="!widget && section === 'properties'" class="helper">{{ vt('Выберите объект на холсте или в списке.') }}</p>
      </div>
      <p v-if="conflict" class="warning" role="alert">{{ vt('Профиль обновлён на телефоне. Сохраните черновик как отдельную раскладку.') }}</p>
      <p v-if="error || previewError" class="error" role="alert">{{ translatedError(error || previewError) }}</p>
      <footer>
        <button @click="action(closeEditor)" :disabled="busy">{{ vt('Отмена') }} <kbd>Esc</kbd></button>
        <button class="primary" :disabled="busy" @click="action(save)">{{ vt(conflict ? 'Сохранить копию' : 'Сохранить') }}</button>
      </footer>
    </aside>
  </div>
</template>
