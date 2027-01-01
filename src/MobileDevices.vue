<script setup lang="ts">
import { computed, provide, ref, watch } from 'vue'
import { hudLanguage, locale, translatedError, vt } from './i18n'
import { action, config, native } from './bridge'
import { copy, type Layout } from './model'
import { cockpitPages, isCockpit, nextPage, overviewPage } from './widgets/catalog'
import { cockpitSample } from './widgets/demo'
import { mobilePresets, withLayout, type MobileProfile } from './mobile-model'
import {
  answerMobile, enableMobile, forgetMobile, mobileEditing, mobileError, mobileSaved,
  mobileStatus as status, portrait, saveMobile, screen, turnMobilePage,
  selectMobile, selectedMobile, renameMobile, mobileProfiles,
} from './mobile'
import Scene from './Scene.vue'
import MobileTemplates from './MobileTemplates.vue'

const tabs = { connect: 'Подключение', devices: 'Мои устройства', layouts: 'Раскладки', metrics: 'Диагностика' } as const
const tab = defineModel<keyof typeof tabs>({ required: true })
const methods = ['Wi-Fi', 'USB', 'Bluetooth'] as const
const method = ref<typeof methods[number]>('Wi-Fi')
const address = ref('')
const endpoint = computed(() => status.value.endpoints.find(e => e.address === address.value) ?? status.value.endpoints[0])
const connected = computed(() => status.value.connected)
const attachTo = ref<Record<string, string>>({})
const editingName = ref('')
const deviceName = ref('')
const active = (id: string) => status.value.connections.find(c => c.id === id)
const selectedName = computed(() => status.value.devices.find(d => d.id === selectedMobile.value)?.name)
const panelName = (id: string) => {
  const panel = mobileProfiles.value[id]?.profile
  return panel?.layouts[panel.activeLayoutId]?.name
}
function editDevice(id: string) {
  selectMobile(id)
  tab.value = 'layouts'
}
function rename(id: string) {
  return run(async () => {
    await renameMobile(id, deviceName.value)
    editingName.value = ''
  })
}
const busy = ref(false)
const revokeId = ref('')
const profile = computed(() => mobileSaved.value?.profile)
const layout = computed(() => profile.value?.layouts[profile.value.activeLayoutId])
const name = ref('')
const deleting = ref(false)
const desktopId = ref(config.value.activeLayoutId)
const addDialog = ref<HTMLDialogElement>()
const units = [
  { key: 'speed', label: 'Скорость', options: { kmh: 'км/ч', mph: 'миль/ч' } },
  { key: 'temperature', label: 'Температура', options: { c: '°C', f: '°F' } },
  { key: 'pressure', label: 'Давление', options: { psi: 'psi', kpa: 'кПа' } },
] as const
provide(hudLanguage, computed(() => profile.value?.locale ?? locale.value))
watch(layout, value => {
  name.value = value?.name ?? ''
  deleting.value = false
}, { immediate: true })

const aspect = computed(() => screen.value.width / screen.value.height)
const cockpit = computed(() => layout.value?.extras?.find(w => w.enabled !== false && isCockpit(w.key)))
const sample = computed(() => cockpitSample(cockpit.value?.options))
const offset = (id?: string) => id ? (status.value.offsets[id] ?? status.value.pageOffset) : status.value.pageOffset
const page = computed(() => cockpitPages.find(p =>
  p.id === nextPage(Number(cockpit.value?.options.page ?? overviewPage), offset(cockpit.value?.id))))
const preview = computed(() => [
  ...(layout.value?.assistEnabled === false ? [] : layout.value?.widgets ?? []),
  ...(layout.value?.extras ?? []).map(w => isCockpit(w.key)
    ? { ...w, options: { ...w.options, page: nextPage(Number(w.options.page ?? overviewPage), offset(w.id)) } } : w),
])

async function run(task: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  try { await action(task) } finally { busy.value = false }
}
function update(change: (p: MobileProfile) => void) {
  return run(async () => {
    const saved = mobileSaved.value!
    const draft = copy(saved.profile)
    change(draft)
    await saveMobile(draft, saved.revision)
  })
}
function add(source?: Layout, presetName?: string) {
  return run(async () => {
    const saved = mobileSaved.value!
    let title = presetName ?? (source ? source.name.slice(0, 55) + ' ' + vt('(копия)') : vt('Новая раскладка'))
    if (presetName) {
      const names = new Set(Object.values(saved.profile.layouts).map(l => l.name))
      for (let i = 2; names.has(title); i++) title = `${presetName} (${i})`
    }
    await saveMobile(withLayout(saved.profile, source, title), saved.revision)
    addDialog.value?.close()
  })
}
function remove() {
  return update(draft => {
    delete draft.layouts[draft.activeLayoutId]
    draft.activeLayoutId = Object.keys(draft.layouts)[0]
  })
}
function changeUnit(key: keyof MobileProfile['units'], value: string) {
  return update(draft => { draft.units = { ...draft.units, [key]: value } })
}
</script>

<template>
  <div class="mobile">
    <nav class="settings-tabs" :aria-label="vt('Мобильные устройства')">
      <button v-for="(label, key) in tabs" :key="key" :aria-pressed="tab === key" @click="tab = key">{{ vt(label) }}</button>
    </nav>
    <p v-if="mobileError || status.warning" role="alert" class="warning">{{ translatedError(mobileError || status.warning) }}</p>
    <section v-for="pending in status.requests" :key="pending.id + pending.code" role="alert" class="panel request">
      <h2>{{ vt('Запрос на подключение') }} · {{ pending.name }}</h2>
      <p>{{ vt('Сверьте все 12 символов на обоих устройствах. Если коды различаются, отклоните запрос.') }}</p>
      <strong>{{ pending.code }}</strong>
      <label v-if="status.devices.length" class="inline-form">
        {{ vt('Использовать экран') }}
        <select :value="attachTo[pending.code] ?? ''" @change="attachTo[pending.code] = ($event.target as HTMLSelectElement).value">
          <option value="">{{ vt('Новый экран') }}</option>
          <option v-for="d in status.devices" :key="d.id" :value="d.id">{{ d.name }} · {{ d.id.slice(0, 6) }}</option>
        </select>
      </label>
      <p v-if="status.devices.length" class="helper">{{ vt('После переустановки приложения или смены способа подключения выберите прежний экран, чтобы вернуть раскладки. Текущее соединение заменится.') }}</p>
      <div class="layout-actions">
        <button class="primary" :disabled="busy" @click="run(() => answerMobile(pending, true, attachTo[pending.code]))">{{ vt('Коды совпадают') }}</button>
        <button :disabled="busy" @click="run(() => answerMobile(pending, false))">{{ vt('Отклонить') }}</button>
      </div>
    </section>
    <label v-if="status.devices.length && (tab === 'layouts' || tab === 'metrics')" class="screen-picker">
      <span>{{ vt('Устройство') }}</span>
      <select :value="selectedMobile" :disabled="busy" @change="selectMobile(($event.target as HTMLSelectElement).value)">
        <option value="">{{ vt('Шаблоны ПК') }}</option>
        <option v-for="d in status.devices" :key="d.id" :value="d.id">
          {{ active(d.id) ? '● ' : '' }}{{ d.name }} · {{ d.id.slice(0, 6) }}
        </option>
      </select>
      <span class="helper">{{ selectedMobile ? vt(connected ? 'Подключено' : 'Без подключения') : vt('Изменения шаблона получат все связанные экраны.') }}</span>
    </label>
    <template v-if="tab === 'connect'">
      <section class="panel">
        <header class="panel-head">
          <h2>{{ vt('Связь с Android') }}</h2>
          <button role="switch" class="inline-toggle" :aria-checked="status.enabled" :aria-label="vt('Разрешить подключение')"
            :disabled="busy || !native" @click="run(() => enableMobile(!status.enabled))">
            <span class="switch-dot" aria-hidden="true" />{{ vt(status.enabled ? 'Включено' : 'Выключено') }}
          </button>
        </header>
        <div class="connect-grid">
          <div>
            <p v-if="!native" class="helper">{{ vt('Подключение доступно в приложении Ovelair для Windows. Раскладки можно проверить здесь.') }}</p>
            <p v-else-if="!status.enabled" class="helper">{{ vt('Включите подключение и откройте Ovelair на телефоне.') }}</p>
            <p v-else-if="status.connections.length" class="online">{{ vt('Подключено') }} · {{ status.connections.map(c => c.name).join(', ') }}</p>
            <p v-else class="helper">{{ vt('Ожидание подключения') }}</p>
            <div class="settings-tabs" role="group" :aria-label="vt('Способ подключения')">
              <button v-for="m in methods" :key="m" :aria-pressed="m === method" @click="method = m">{{ m }}</button>
            </div>
            <template v-if="method === 'Bluetooth'">
              <p>{{ vt('Создайте пару в настройках Bluetooth Windows и Android. В Ovelair на телефоне выберите этот компьютер.') }}</p>
              <p v-if="status.enabled && !status.bluetooth" class="warning">{{ vt('Bluetooth недоступен. Проверьте адаптер Windows.') }}</p>
            </template>
            <template v-else>
              <p v-if="method === 'USB'">{{ vt('Используйте кабель с передачей данных. Включите USB-модем на телефоне и выберите адрес этого подключения.') }}</p>
              <p v-else>{{ vt('Подключите телефон и компьютер к одной локальной сети.') }}</p>
              <template v-if="status.enabled">
                <p v-if="endpoint" class="helper">{{ vt('На телефоне отсканируйте QR-код или введите адрес компьютера.') }}</p>
                <p v-else class="warning">{{ vt('Нет доступных адресов. Проверьте подключение к сети.') }}</p>
                <div class="inline-form">
                  <select v-if="endpoint" :aria-label="vt('Адрес компьютера')" :value="endpoint.address"
                    @change="address = ($event.target as HTMLSelectElement).value">
                    <option v-for="e in status.endpoints" :key="e.address" :value="e.address">{{ e.address }}:{{ status.port }}</option>
                  </select>
                  <span class="helper">{{ vt('Адреса обновляются автоматически.') }}</span>
                </div>
              </template>
            </template>
          </div>
          <img v-if="status.enabled && method !== 'Bluetooth' && endpoint?.qr" :src="endpoint.qr"
            :alt="vt('QR-код для подключения')" width="180" height="180" />
        </div>
      </section>
      <section class="panel quick-start">
        <div>
          <h2>{{ vt('Экран телефона') }}</h2>
          <p class="helper">{{ vt('У мобильного HUD свои раскладки. Их можно настроить до подключения.') }}</p>
        </div>
        <button class="primary" @click="tab = 'layouts'">{{ vt('Открыть раскладки') }}</button>
      </section>
    </template>
    <section v-else-if="tab === 'devices'" class="panel">
      <header class="panel-head"><h2>{{ vt('Мои устройства') }}</h2><span class="mono">{{ status.devices.length }}</span></header>
      <p v-if="!status.devices.length" class="layout-hint">{{ vt('Здесь появятся устройства, которым вы разрешите подключение.') }}</p>
      <ul class="device-list">
        <li v-for="device in status.devices" :key="device.id">
          <div>
            <strong>{{ device.name }}</strong>
            <span class="mono helper">{{ device.id.slice(0, 6) }}</span>
            <p class="helper">{{ panelName(device.id) }}</p>
            <p v-if="active(device.id)" class="online">
              {{ active(device.id)?.transport === 'tcp' ? 'Wi-Fi / USB' : 'Bluetooth' }}
              · {{ active(device.id)?.width }} × {{ active(device.id)?.height }}
              · {{ active(device.id)?.hz }} {{ vt('Гц') }}
            </p>
            <p v-else class="helper">{{ vt('Без подключения') }}</p>
          </div>
          <form v-if="editingName === device.id" class="inline-form" @submit.prevent="rename(device.id)">
            <input v-model="deviceName" maxlength="64" required :aria-label="vt('Название устройства')" />
            <button class="primary" :disabled="busy || !deviceName.trim()">{{ vt('Сохранить') }}</button>
            <button type="button" @click="editingName = ''">{{ vt('Отмена') }}</button>
          </form>
          <div v-else class="layout-actions">
            <template v-if="revokeId === device.id">
              <button class="danger" :disabled="busy" @click="run(() => forgetMobile(device.id))">{{ vt('Отозвать доступ') }}</button>
              <button @click="revokeId = ''">{{ vt('Отмена') }}</button>
            </template>
            <template v-else>
              <button :disabled="busy" @click="editDevice(device.id)">{{ vt('Раскладки') }}</button>
              <button :disabled="busy" @click="editingName = device.id; deviceName = device.name">{{ vt('Переименовать') }}</button>
              <button class="text-btn danger" @click="revokeId = device.id">{{ vt('Забыть устройство') }}</button>
            </template>
          </div>
        </li>
      </ul>
    </section>
    <template v-else-if="tab === 'layouts'">
      <template v-if="profile && layout">
        <div class="layout-controls">
          <div class="layout-bar">
            <label>
              <span class="mini-label">{{ vt('Раскладка') }}</span>
              <select :aria-label="vt('Мобильная раскладка')" :disabled="busy" :value="profile.activeLayoutId"
                @change="update(p => { p.activeLayoutId = ($event.target as HTMLSelectElement).value })">
                <option v-for="(l, id) in profile.layouts" :value="id" :key="id">{{ l.name }}</option>
              </select>
            </label>
            <div class="layout-actions">
              <button :disabled="busy" @click="desktopId = config.activeLayoutId; addDialog?.showModal()">{{ vt('Новая раскладка') }}</button>
              <button class="primary" :disabled="busy" @click="mobileEditing = true">{{ vt('Открыть редактор') }}</button>
            </div>
          </div>
          <MobileTemplates v-if="status.devices.length && mobileSaved" :key="selectedMobile + ':' + profile.activeLayoutId"
            :saved="mobileSaved" :busy="busy" :run="run" />
          <details class="layout-management">
            <summary>{{ vt('Управление раскладками') }}</summary>
            <div class="layout-manage-body">
              <form class="inline-form" @submit.prevent="update(p => { p.layouts[p.activeLayoutId].name = name.trim() })">
                <input v-model="name" required maxlength="64" :aria-label="vt('Название раскладки')" />
                <button :disabled="busy || !name.trim() || name.trim() === layout.name">{{ vt('Переименовать') }}</button>
              </form>
              <div class="layout-actions">
                <button :disabled="busy" @click="add(layout)">{{ vt('Дублировать') }}</button>
                <button v-if="!deleting" class="danger" :disabled="busy || Object.keys(profile.layouts).length <= 1" @click="deleting = true">{{ vt('Удалить') }}</button>
                <template v-else>
                  <button class="danger" :disabled="busy" @click="remove">{{ vt('Удалить раскладку') }}</button>
                  <button @click="deleting = false">{{ vt('Отмена') }}</button>
                </template>
              </div>
            </div>
          </details>
          <dialog ref="addDialog" class="detail-dialog" aria-labelledby="new-mobile-title">
            <header class="dialog-header">
              <h2 id="new-mobile-title">{{ vt('Новая раскладка') }}</h2>
              <button type="button" class="icon-btn" :aria-label="vt('Закрыть')" @click="addDialog?.close()">×</button>
            </header>
            <div class="new-layout">
              <span class="mini-label">{{ vt('Добавить готовую раскладку') }}</span>
              <div class="mobile-presets">
                <button v-for="preset in mobilePresets" :key="preset.name" :disabled="busy"
                  @click="add(preset, vt(preset.name))">{{ vt(preset.name) }}</button>
              </div>
              <button :disabled="busy" @click="add()">{{ vt('Пустая раскладка') }}</button>
              <label for="copy-layout">{{ vt('Раскладка на компьютере') }}</label>
              <select id="copy-layout" v-model="desktopId">
                <option v-for="(l, id) in config.layouts" :value="id" :key="id">{{ l.name }}</option>
              </select>
              <p class="helper">{{ vt('Метки, ворота и сетка привязаны к виду из кабины и останутся на игровом мониторе.') }}</p>
              <button class="primary" :disabled="busy || !config.layouts[desktopId]" @click="add(config.layouts[desktopId])">{{ vt('Скопировать с ПК') }}</button>
            </div>
          </dialog>
        </div>
        <div class="dashboard">
          <section class="panel preview-panel">
            <header class="panel-head">
              <h2>{{ vt('Экран телефона') }}</h2>
              <span class="mono">{{ screen.width }} × {{ screen.height }}</span>
            </header>
            <div class="viewport cockpit-surface" :style="{ aspectRatio: aspect, maxWidth: (430 * aspect) + 'px' }">
              <Scene v-if="preview.length" mobile :widgets="preview" :reference-width="screen.width" :reference-height="screen.height"
                :safe="screen.safe" :edge-to-edge="layout.edgeToEdge" :protect-cutout="layout.protectCutout !== false" :theme="layout.theme" :units="profile.units" :data="sample" />
              <p v-else class="layout-hint">{{ vt('Добавьте первый виджет из библиотеки.') }}</p>
            </div>
            <div class="preview-footer">
              <div v-if="cockpit && page" class="page-controls">
                <button :aria-label="vt('Предыдущая страница')" :disabled="busy" @click="run(() => turnMobilePage(-1))">‹</button>
                <span>{{ vt(page.label) }}</span>
                <button :aria-label="vt('Следующая страница')" :disabled="busy" @click="run(() => turnMobilePage(1))">›</button>
              </div>
              <span v-else>{{ vt('Пример') }}</span>
              <button v-if="!connected" class="text-btn" @click="portrait = !portrait">{{ vt('Повернуть экран') }}</button>
              <span v-else class="online">{{ connected.name }}</span>
            </div>
          </section>
          <section class="panel controls">
            <header class="panel-head"><h2>{{ vt('Настройки HUD') }}</h2></header>
            <label>{{ vt('Язык') }}
              <select :disabled="busy" :value="profile.locale"
                @change="update(p => { p.locale = ($event.target as HTMLSelectElement).value === 'ru' ? 'ru' : 'en' })">
                <option value="ru">Русский</option><option value="en">English</option>
              </select>
            </label>
            <label v-for="unit in units" :key="unit.key">
              {{ vt(unit.label) }}
              <select :disabled="busy" :value="profile.units[unit.key]" @change="changeUnit(unit.key, ($event.target as HTMLSelectElement).value)">
                <option v-for="(label, value) in unit.options" :key="value" :value="value">{{ vt(label) }}</option>
              </select>
            </label>
          </section>
        </div>
      </template>
    </template>
    <section v-else class="panel details-panel">
      <header class="panel-head"><h2>{{ vt('Диагностика') }}</h2></header>
      <dl>
        <div><dt>{{ vt('Устройство') }}</dt><dd>{{ selectedName ?? vt('Шаблоны ПК') }}</dd></div>
        <div><dt>{{ vt('Способ подключения') }}</dt><dd>{{ connected ? connected.transport === 'bluetooth' ? 'Bluetooth' : 'Wi-Fi / USB' : '—' }}</dd></div>
        <div><dt>{{ vt('Рабочая область') }}</dt><dd>{{ connected ? screen.width + ' × ' + screen.height : '—' }}</dd></div>
        <div><dt>{{ vt('Частота отправки данных') }}</dt><dd>{{ connected ? Math.round(connected.hz) + ' ' + vt('Гц') : '—' }}</dd></div>
        <div><dt>{{ vt('Скорость передачи') }}</dt><dd>{{ connected ? (connected.bytesPerSecond / 1024).toFixed(1) + ' ' + vt('КиБ/с') : '—' }}</dd></div>
        <div><dt>{{ vt('Версия профиля') }}</dt><dd>{{ mobileSaved?.revision ?? '—' }}</dd></div>
      </dl>
    </section>
  </div>
</template>

<style scoped>
.mobile { font-size: 14px; }
.mobile p { line-height: 1.5; margin: 0; }
.mobile .helper { color: var(--muted); }
.mobile .warning, .mobile > .panel + .panel, .request { margin-block: 12px; }
.mobile .settings-tabs, .mobile .panel-head { gap: 6px; flex-wrap: wrap; }
.mobile .online { color: #49dfac; }
.mobile :is(.online, .device-list, .request, dd) { overflow-wrap: anywhere; }
.mobile .request { display: grid; gap: 10px; padding: 18px; border-color: var(--lime); }
.request strong { font: bold 22px var(--mono); letter-spacing: .12em; color: var(--lime); }
.connect-grid { display: flex; padding: 18px; align-items: center; gap: 18px; flex-wrap: wrap; }
.connect-grid > div { flex: 1 1 300px; display: grid; gap: 12px; }
.connect-grid .settings-tabs { margin: 0; }
.connect-grid img { background: white; border-radius: 6px; }
.quick-start, .device-list li { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: wrap; padding: 16px; }
.quick-start h2, .request h2 { font-size: 15px; margin: 0 0 5px; }
.device-list { list-style: none; padding: 0; margin: 0; }
.device-list li + li { border-top: 1px solid var(--border); }
.screen-picker { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; margin: 12px 0; }
.screen-picker select { max-width: min(390px, 100%); }
.mobile .device-list p { font-size: 13px; }
.device-list strong { margin-right: 10px; }
.new-layout { display: grid; gap: 10px; padding: 20px; max-height: 72vh; overflow-y: auto; }
.mobile-presets { display: grid; grid-template-columns: repeat(2, 1fr); gap: 8px; }
.new-layout label { margin-top: 12px; }
.mobile .controls label { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 10px 12px; }
.mobile .controls select { min-width: 88px; }
.mobile .preview-panel .viewport { width: 100%; display: grid; place-items: center; }
.mobile .preview-footer { flex-wrap: wrap; gap: 8px; }
.mobile .details-panel dd { text-align: right; }
</style>
