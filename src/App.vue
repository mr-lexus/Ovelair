<script setup lang="ts">
import { vt, translatedError } from './i18n'
import { computed, onMounted, onBeforeUnmount, ref, watch } from 'vue'
import {
  start,
  config,
  frame,
  ready,
  invalid,
  error,
  demo,
  edit,
  persist,
  action,
  native,
  offlineEditing,
  turnPage,
  saveSteeringLog,
} from './bridge'
import {
  copy,
  activeView,
  activeLayout,
  activeGuideLayout,
  guideMode,
  guidePresets,
  ensureView,
  setGuidePreset,
  splitAssist,
  joinAssist,
  markersFor,
  compatible,
  phaseNames,
  labels,
  type Signal,
  type GuidePreset,
} from './model'
import Scene from './Scene.vue'
import TitleBar from './TitleBar.vue'
import Editor from './Editor.vue'
import GuideHelp from './GuideHelp.vue'
import WidgetHelp from './WidgetHelp.vue'
import Updates from './Updates.vue'
import Discover from './Discover.vue'
import { update, checkUpdates } from './updates'
import Catalog from './Catalog.vue'
import LayoutControls from './LayoutControls.vue'
import DesktopSettings from './DesktopSettings.vue'
import GameSetup from './GameSetup.vue'
import MobileDevices from './MobileDevices.vue'
import { mobileEditing, mobileStatus, startMobile } from './mobile'
import { addWidget, widgetTitle } from './layout-presets'
import { addons } from './widgets/addons'
import { cockpitPages, isCockpit, nextPage, overviewPage, widgetByKey } from './widgets/catalog'
import { pageActions } from './page-bindings'
import { routePageKey } from './page-controls'
import { cockpitSample } from './widgets/demo'
const hud = new URLSearchParams(location.search).get('window') === 'overlay'
document.documentElement.classList.toggle('hud-window', hud)
document.documentElement.classList.toggle('desktop-main', native && !hud)
const tabs = {
  overlay: 'Мой HUD',
  panels: 'Панели',
  catalog: 'Виджеты',
  mobile: 'Мобильные устройства',
  settings: 'Настройки',
  help: 'Справка',
} as const
const tab = ref<keyof typeof tabs>('overlay')
const helpKey = ref('')
const mobileTab = ref<'connect' | 'devices' | 'layouts' | 'metrics'>('connect')
const settingsTab = ref<'general' | 'metrics' | 'games' | 'updates' | 'discover'>('general')
const steeringPath = ref('')
const savingSteering = ref(false)
async function exportSteering() {
  savingSteering.value = true
  steeringPath.value = ''
  try {
    steeringPath.value = await saveSteeringLog()
  } finally {
    savingSteering.value = false
  }
}
const navPaths = {
  overlay: 'M2.5 4.5h15v11h-15zM6 11v2m4-5v5m4-3v3',
  panels: 'M2 15a8.6 8.6 0 1 1 16 0H2zm8-4 4-5M6 9l-1-1m5-2V4m5 7h1M10 10a1 1 0 1 0 .1 0',
  catalog: 'M3 3h5v5H3zm9 0h5v5h-5zM3 12h5v5H3zm9 0h5v5h-5z',
  mobile: 'M6 2h8q1 0 1 1v14q0 1-1 1H6q-1 0-1-1V3q0-1 1-1M9 15h2',
  settings: 'M3 5h5m3 0h6M3 10h9m3 0h2M3 15h2m3 0h9M8 3v4m4 1v4m-7 1v4',
  help: 'M3 4h5l2 2 2-2h5v12h-5l-2 1-2-1H3zm7 2v11',
}
function scrollGuide() { document.querySelector('.help-section')?.scrollIntoView() }
function navigate(next: keyof typeof tabs, panel: 'general' | 'metrics' = 'general') {
  helpKey.value = ''
  tab.value = next
  settingsTab.value = panel
}
const car = computed(() => frame.value.telemetry.carModel)
const hudLayout = computed(() => activeLayout(config.value))
const profile = computed(() => config.value.cars[car.value])
const view = computed(() => activeView(config.value, car.value))
const preset = computed(() => guideMode(hudLayout.value, view.value))
const currentLayout = computed(() => activeGuideLayout(view.value, preset.value))
const gameAspect = computed(() => frame.value.aspect)
const guides = computed(() =>
  markersFor(config.value, car.value, gameAspect.value),
)
const grid = computed(() =>
  preset.value === 'grid' ? guides.value : undefined,
)
const assistMode = computed(() =>
  hudLayout.value.widgets.length === 1 ? 'combined' : 'split',
)
const cockpit = computed(() => hudLayout.value.extras?.find(w => w.enabled !== false && isCockpit(w.key)))
const currentPage = computed(() => {
  const page = nextPage(Number(cockpit.value?.options.page ?? overviewPage),
    frame.value.pageOffsets?.[cockpit.value?.id ?? ''] ?? frame.value.pageOffset)
  return cockpitPages.findIndex(item => item.id === page)
})
const previewWidgets = computed(() => [
  // Show both lamp positions on the layout preview, with only the active one lit.
  ...(hudLayout.value.assistEnabled === false ? [] : hudLayout.value.widgets.map(w => ({
    ...w, lamps: w.lamps.map(lamp => ({ ...lamp, idle: true })),
  }))),
  ...(hudLayout.value.extras ?? []).map(w => isCockpit(w.key)
    ? { ...w, options: { ...w.options, page: nextPage(Number(w.options.page ?? overviewPage), frame.value.pageOffsets?.[w.id] ?? frame.value.pageOffset) } } : w),
  ...guides.value,
])
const lamps = computed(() => hudLayout.value.widgets.flatMap((w) => w.lamps))
const showingEditor = computed(
  () => ready.value && frame.value.editing && (hud || !native),
)
const friendlyCar = computed(() =>
  car.value === 'demo_gt3'
    ? vt('Демо GT3')
    : car.value
        .replaceAll('_', ' ')
        .replace(/\b(gt\d|bmw|amg|acc)\b/gi, (s) => s.toUpperCase()) ||
      vt('Машина не выбрана'),
)
const status = computed(() => vt(phaseNames[frame.value.telemetry.phase]))
const simulator = computed(() => {
  if (frame.value.simulator === 'assettoCorsa') return 'AC'
  if (frame.value.simulator === 'competizione') return 'ACC'
  return ''
})
const fresh = computed(() =>
  ['live', 'demo'].includes(frame.value.telemetry.phase),
)
const locked = computed(() => !ready.value || invalid.value || frame.value.editing)
const initialWidget = ref('')
const standardWidgetsOpen = ref(false)
const previewSample = computed(() => cockpitSample(cockpit.value?.options))

const addedKey = ref('')
const templateKey = ref('')
watch(offlineEditing, (active) => {
  if (!active) {
    initialWidget.value = ''
    templateKey.value = ''
  }
})
function customize(key: string) {
  templateKey.value = key
  offlineEditing.value = true
}
watch(tab, () => { addedKey.value = '' })
function inspect(id: string) {
  initialWidget.value = id
  offlineEditing.value = true
}
async function addFromCatalog(key: string, page?: number) {
  const draft = copy(config.value)
  const layout = activeLayout(draft)
  const id = addWidget(layout, key)
  if (page !== undefined && isCockpit(key)) layout.extras!.find(w => w.id === id)!.options.page = page
  await persist(draft)
  addedKey.value = key
}
async function changeVisibility() {
  const draft = copy(config.value)
  draft.hudEnabled = !draft.hudEnabled
  await persist(draft)
}
async function changeWidgetVisibility(id: string) {
  const draft = copy(config.value)
  const widget = activeLayout(draft).extras?.find((entry) => entry.id === id)
  if (!widget) return
  widget.enabled = widget.enabled === false
  await persist(draft)
}
async function changeIdle(signal: Signal) {
  const c = copy(config.value)
  const l = activeLayout(c).widgets.flatMap((w) => w.lamps).find((l) => l.signal === signal)!
  l.idle = !l.idle
  await persist(c)
}
async function changeGuidePreset(e: Event) {
  const mode = (e.target as HTMLSelectElement).value as GuidePreset
  const draft = copy(config.value)
  const layout = activeLayout(draft)
  if (layout.guideMode !== 'car-view') {
    layout.guideMode = mode
    await persist(draft)
    return
  }
  const target = ensureView(
    draft,
    car.value,
    profile.value?.active ?? 'Кокпит',
    frame.value.aspect,
  )
  setGuidePreset(target, mode, frame.value.aspect)
  await persist(draft)
}
async function changeAssistMode(e: Event) {
  const draft = copy(config.value)
  if ((e.target as HTMLSelectElement).value === 'split') splitAssist(activeLayout(draft))
  else joinAssist(activeLayout(draft))
  await persist(draft)
}
async function changeView(e: Event) {
  const c = copy(config.value)
  c.cars[car.value].active = (e.target as HTMLSelectElement).value
  await persist(c)
}
function pageKey(event: KeyboardEvent) {
  if ((tab.value === 'overlay' || tab.value === 'mobile') && !offlineEditing.value &&
      !mobileEditing.value && !locked.value) routePageKey(event)
}
onMounted(start)
onMounted(() => { if (!hud) void checkUpdates() })
onMounted(() => { if (!hud) void startMobile() })
onMounted(() => { if (!hud) window.addEventListener('keydown', pageKey) })
onBeforeUnmount(() => window.removeEventListener('keydown', pageKey))
</script>
<template>
  <TitleBar v-if="!hud" :native="native" />
  <Editor v-if="!hud && mobileEditing" offline mobile />
  <Editor v-else-if="showingEditor || (!hud && offlineEditing)" :offline="!hud && offlineEditing" :initial="initialWidget" :template-key="templateKey" />
  <div v-else-if="!hud" class="shell">
    <aside class="console-nav">
      <nav :aria-label="vt('Разделы')">
        <button v-for="(title, key) in tabs" :key="key" :class="{ active: tab === key }"
          :aria-current="tab === key ? 'page' : undefined" @click="navigate(key)">
          <svg viewBox="0 0 20 20" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">
            <path :d="navPaths[key]" />
          </svg>
          {{ vt(title) }}
        </button>
      </nav>
      <button v-if="update" class="text-btn" @click="navigate('settings'); settingsTab = 'updates'">↑ v{{ update.version }}</button>
      <div class="console-game">
        <strong>{{ simulator || 'AC / ACC' }}</strong>
        <span>
          Assetto Corsa
          <template v-if="simulator !== 'AC'"><br />{{ simulator ? 'Competizione' : 'Assetto Corsa Competizione' }}</template>
        </span>
      </div>
    </aside>
    <main>
      <button v-if="tab !== 'mobile' && mobileStatus.pending" class="pairing-alert"
        @click="navigate('mobile'); mobileTab = 'connect'">{{ vt('Запрос на подключение') }} · {{ mobileStatus.pending.name }} →</button>
      <p v-if="error || frame.notice" class="error" role="alert">
        {{ translatedError(error || frame.notice) }}
      </p>
      <section class="page-heading">
        <div>
          <h1>{{ vt(tabs[tab]) }}</h1>
        </div>
        <div class="heading-actions">
          <button class="connection" :class="{ online: fresh }" :title="vt('Диагностика')" @click="navigate('settings', 'metrics')">
            <i aria-hidden="true" />{{ status }}
          </button>
          <button v-if="tab === 'overlay'" class="hud-toggle" :disabled="locked" role="switch"
          :aria-label="vt('Показывать HUD')" :aria-checked="config.hudEnabled" @click="action(changeVisibility)">
          <span aria-hidden="true" class="switch-dot" />{{ config.hudEnabled ? vt('HUD включён') : vt('HUD скрыт') }}
          </button>
        </div>
      </section>
      <template v-if="tab === 'overlay'">
        <LayoutControls :disabled="locked" :overlay-ready="!locked && (frame.gameAvailable || frame.demo)" />
        <div class="dashboard">
          <section class="panel preview-panel">
            <header class="panel-head">
              <h2>{{ vt('Предпросмотр') }}</h2>
              <span class="preview-source">{{ vt('Пример') }}</span>
            </header>
            <div class="viewport cockpit-surface" :style="{ aspectRatio: frame.aspect, maxWidth: (540 * frame.aspect) + 'px' }">
              <Scene
                :widgets="previewWidgets"
                :guide-grid="grid"
                :data="previewSample" :reference-width="frame.viewportWidth ?? 1920"
                :units="config.units"
                :theme="hudLayout.theme"
              />
            </div>
            <div class="preview-footer">
              <div v-if="cockpit" class="page-controls">
                <button :disabled="locked" :aria-label="vt(pageActions[0])" @click="action(() => turnPage(-1))">‹</button>
                <span aria-live="polite">{{ currentPage + 1 }}/{{ cockpitPages.length }} · {{ vt(cockpitPages[currentPage].label) }}</span>
                <button :disabled="locked" :aria-label="vt(pageActions[1])" @click="action(() => turnPage(1))">›</button>
                <button class="text-btn" :title="vt('Кнопки листания')" @click="navigate('settings')">{{ vt('Кнопки') }}</button>
              </div>
              <span v-else class="muted">{{ vt('Телеметрия для предпросмотра') }}</span>
              <button class="inline-toggle" role="switch" :aria-label="vt('Деморежим')"
                :aria-checked="frame.demo" :disabled="locked" @click="action(() => demo(!frame.demo))">
                <span class="switch-dot" aria-hidden="true" /> {{ vt('Демо') }}
              </button>
            </div>
          </section>
          <section class="panel widget-panel">
            <header class="panel-head">
              <h2>{{ vt('В раскладке') }}</h2>
              <button class="text-btn catalog-link" @click="tab = 'catalog'">{{ vt('+ Виджет') }}</button>
            </header>
            <ul v-if="hudLayout.extras?.length" class="layout-widgets">
              <li v-for="widget in hudLayout.extras" :key="widget.id">
                <button class="text-btn widget-select-name" :disabled="locked" @click="inspect(widget.id)">
                  {{ widgetTitle(widget.key) }}
                  <small v-if="!widgetByKey.has(widget.key) && !addons.has(widget.key)">{{ vt('Недоступен') }}</small>
                </button>
                <button class="inline-toggle" role="switch" :aria-label="`${vt('Показать')} ${widgetTitle(widget.key)}`"
                  :aria-checked="widget.enabled !== false" :disabled="locked"
                  @click="action(() => changeWidgetVisibility(widget.id))">
                  <span class="switch-dot" aria-hidden="true" />
                </button>
              </li>
            </ul>
            <p v-else class="layout-hint">{{ vt('Добавьте виджет или выберите готовую раскладку.') }}</p>
            <details class="standard-widgets" :open="standardWidgetsOpen"
              @toggle="standardWidgetsOpen = ($event.currentTarget as HTMLDetailsElement).open">
              <summary>{{ vt('TC/ABS и ориентиры') }}</summary>
            <div class="widget-row" v-for="l in hudLayout.assistEnabled !== false ? lamps : []" :key="l.signal">
              <div class="signal-icon" :style="{ '--accent': l.color }">
                {{ labels[l.signal] }}
              </div>
              <div>
                <h3>
                  {{
                    l.signal === 'tcActive'
                      ? vt('Трекшн-контроль')
                      : vt('Антиблокировка')
                  }}
                </h3>
                <button
                  class="text-btn"
                  :disabled="locked"
                  @click="action(() => changeIdle(l.signal))"
                >
                  {{ l.idle ? vt('Приглушён в покое') : vt('Скрыт в покое') }}
                  <span>⇄</span>
                </button>
              </div>
            </div>
            <div class="widget-row">
              <div class="signal-icon guides-icon">⌖</div>
              <div>
                <h3>{{ vt('Габариты') }}</h3>
                <div class="widget-control">
                  <select
                    :aria-label="vt('Помощь с габаритами')"
                    :value="preset"
                    :disabled="locked || (!car && hudLayout.guideMode === 'car-view')"
                    @change="(e) => action(() => changeGuidePreset(e))"
                  >
                    <option
                      v-for="(title, mode) in guidePresets"
                      :key="mode"
                      :value="mode"
                    >
                      {{ vt(title) }}
                    </option>
                  </select>
                  <button
                    class="text-btn guide-help-link"
                    @click="navigate('help'); $nextTick(() => scrollGuide())"
                  >
                    {{ vt('Как настроить') }}
                  </button>
                </div>
              </div>
            </div>
            <div class="widget-foot">
              <label class="mini-label" for="assist-mode"
                >{{ vt('Индикация TC и ABS') }}</label
              >
              <select
                class="widget-select"
                id="assist-mode"
                :value="assistMode"
                :disabled="locked || hudLayout.assistEnabled === false"
                @change="(e) => action(() => changeAssistMode(e))"
              >
                <option value="combined">{{ vt('Одна ячейка TC / ABS') }}</option>
                <option value="split">{{ vt('Раздельные индикаторы') }}</option>
              </select>
            </div>
            </details>
          </section>
        </div>
        <div class="lower-grid">
          <section class="panel profile">
            <div class="mini-label">{{ vt('Профиль машины') }}</div>
            <h2 class="car-name">{{ friendlyCar }}</h2>
            <select
              v-if="profile"
              :value="profile.active"
              @change="(e) => action(() => changeView(e))"
              :aria-label="vt('Активный вид')"
            >
              <option v-for="(_, k) in profile.views" :key="k">{{ k === 'Кокпит' ? vt(k) : k }}</option>
            </select>
            <span v-else class="muted">{{
              car
                ? vt('Откройте редактор для калибровки.')
                : vt('Профиль загрузится при подключении к игре.')
            }}</span>
            <p
              v-if="
                currentLayout && !compatible(currentLayout.aspect, frame.aspect)
              "
              class="warning"
            >
              {{ vt('Пропорции окна изменились. Проверьте ориентиры в редакторе.') }}
            </p>
            <p v-else-if="preset !== 'off' && !guides.length && hudLayout.guideMode !== 'car-view'" class="helper">
              {{ vt('Ориентиры появятся после калибровки в редакторе поверх игры.') }}
            </p>
          </section>
        </div>
      </template>
      <Catalog v-else-if="tab === 'catalog' || tab === 'panels'" :key="tab" :gallery="tab === 'panels'"
        @help="key => { helpKey = key; tab = 'help' }" @customize="customize" :units="config.units" :disabled="locked" :added-key="addedKey" :error="error"
        :theme="hudLayout.theme ?? 'classic'" :layout-name="hudLayout.name"
        @add="(key, page) => action(() => addFromCatalog(key, page))" @closed="addedKey = ''" />
      <template v-else-if="tab === 'help'">
        <WidgetHelp :initial="helpKey" @back="navigate(helpKey.startsWith('dash-') ? 'panels' : 'catalog')" />
        <GuideHelp :shortcut="config.shortcut" />
      </template>
      <MobileDevices v-else-if="tab === 'mobile'" v-model="mobileTab" />
      <template v-else>
        <nav class="settings-tabs" :aria-label="vt('Настройки')">
          <button :aria-pressed="settingsTab === 'general'" @click="settingsTab = 'general'">{{ vt('Основные') }}</button>
          <button :aria-pressed="settingsTab === 'games'" @click="settingsTab = 'games'">{{ vt('Подключение к играм') }}</button>
          <button :aria-pressed="settingsTab === 'metrics'" @click="settingsTab = 'metrics'">{{ vt('Диагностика') }}</button>
          <button :aria-pressed="settingsTab === 'updates'" @click="settingsTab = 'updates'">{{ config.locale === 'en' ? 'Updates' : 'Обновления' }}</button>
          <button :aria-pressed="settingsTab === 'discover'" @click="settingsTab = 'discover'">{{ config.locale === 'en' ? 'Apps' : 'Приложения' }}</button>
        </nav>
        <section v-if="settingsTab === 'metrics'" class="panel details-panel">
        <header class="panel-head">
          <h2>{{ vt('Телеметрия') }}</h2>
          <span class="mono">{{
            frame.demo ? 'DEMO' : [simulator, 'SHARED MEMORY'].filter(Boolean).join(' ')
          }}</span>
        </header>
        <dl>
          <div>
            <dt>{{ vt('Источник') }}</dt>
            <dd>{{ status }}</dd>
          </div>
          <template v-if="simulator === 'AC' && !frame.demo">
            <div>
              <dt>UDP · TC / ABS</dt>
              <dd>{{ vt(frame.telemetry.sample?.ac?.udp ? 'Есть данные' : 'Нет данных') }}</dd>
            </div>
            <div>
              <dt>Ovelair · {{ vt('Радар и интервалы') }}</dt>
              <dd>{{ vt(frame.telemetry.sample?.ac?.plugin ? 'Есть данные' : 'Нет данных') }}</dd>
            </div>
          </template>
          <div>
            <dt>{{ vt('Пакеты Physics') }}</dt>
            <dd>{{ frame.telemetry.received }}</dd>
          </div>
          <div>
            <dt>{{ vt('Пропущено по packetID') }}</dt>
            <dd>{{ frame.telemetry.skipped }}</dd>
          </div>
          <div>
            <dt>{{ vt('Максимальный интервал чтения') }}</dt>
            <dd>{{ frame.telemetry.maxIntervalMs }} {{ vt('мс') }}</dd>
          </div>
          <div>
            <dt>{{ vt('Задержка отображения, p95') }}</dt>
            <dd>
              {{
                frame.latencyP95Ms === null
                  ? vt('Нет измерений')
                  : frame.latencyP95Ms + ' ' + vt('мс')
              }}
            </dd>
          </div>
        </dl>
        <p v-if="simulator === 'AC' && !frame.demo && fresh && !frame.telemetry.sample?.ac?.plugin">
          {{ vt('Включите Ovelair в настройках Assetto Corsa в разделе «Основные» и перезапустите заезд.') }}
        </p>
        <div v-if="native && !frame.demo" class="steering-log">
          <div>
            <strong>{{ vt('Перекрут руля') }}</strong>
            <p>{{ vt('Запись включает усилие руля, скольжение шин и показания индикатора за последние две минуты заезда.') }}</p>
          </div>
          <button :disabled="savingSteering" @click="action(exportSteering)">
            {{ vt(savingSteering ? 'Сохранение…' : 'Сохранить запись руля') }}
          </button>
          <p v-if="steeringPath" role="status">{{ vt('Запись сохранена') }} · {{ steeringPath }}</p>
        </div>
      </section>
        <GameSetup v-else-if="settingsTab === 'games'" :english="config.locale === 'en'" />
        <Updates v-else-if="settingsTab === 'updates'" />
        <Discover v-else-if="settingsTab === 'discover'" />
        <DesktopSettings v-else :disabled="locked" />
      </template>
    </main>
  </div>
</template>
