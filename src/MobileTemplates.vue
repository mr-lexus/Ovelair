<script setup lang="ts">
import { computed, ref } from 'vue'
import { vt } from './i18n'
import { distributeLayout, manageLink, mobileProfiles, mobileStatus, selectedMobile, selectMobile } from './mobile'
import type { MobileSaved } from './mobile-model'
import { widgetByKey } from './widgets/catalog'

const props = defineProps<{
  saved: MobileSaved
  busy: boolean
  run: (task: () => Promise<void>) => Promise<void>
}>()
const activeId = computed(() => props.saved.profile.activeLayoutId)
const layout = computed(() => props.saved.profile.layouts[activeId.value])
const link = computed(() => props.saved.links?.[activeId.value])
const available = computed(() => mobileStatus.value.devices.filter(d => d.id !== selectedMobile.value))
const following = computed(() => available.value.filter(d =>
  Object.values(mobileProfiles.value[d.id]?.links ?? {}).some(l => l.template === activeId.value),
))
const dialog = ref<HTMLDialogElement>()
const selected = ref<string[]>([])
const linked = ref(false)
const confirm = ref<'detach' | 'reset'>()

function distribute() {
  selected.value = []
  linked.value = false
  dialog.value?.showModal()
}
function submit() {
  return props.run(async () => {
    await distributeLayout(selected.value, linked.value)
    dialog.value?.close()
    if (selected.value.length === 1) selectMobile(selected.value[0])
  })
}

const labels: Record<string, string> = {
  scale: 'Размер', opacity: 'Непрозрачность виджета', accent: 'Акцент', enabled: 'Показывать виджет',
  at: 'Положение', size: 'Размер', width: 'Ширина', height: 'Высота', name: 'Название раскладки',
  showTitle: 'Заголовок', page: 'Стартовая страница', color: 'Цвет', theme: 'Тема HUD', '': 'Порядок слоёв',
  dashboard: 'Панель', cells: 'Ячейки', lamps: 'Индикаторы', edgeToEdge: 'До краёв', protectCutout: 'Защита выреза',
}
function describe(path: string[]) {
  const [list, id] = path
  const label = (key: string) => vt(labels[key] ?? key)
  if (list !== 'extras' && list !== 'widgets') return path.map(label).join(' · ')
  if (!id) return label('')
  const base = link.value && mobileProfiles.value['']?.profile.layouts[link.value.template]
  const widgets = layout.value.extras ?? []
  const widget = widgets.find(w => w.id === id) ?? base?.extras?.find(w => w.id === id)
  const title = list === 'widgets' ? vt('TC и ABS') : vt(widgetByKey.get(widget?.key ?? '')?.title) || id
  const index = widgets.findIndex(w => w.id === id)
  const fields = path.slice(2).filter(key => key !== 'options').map(label)
  return [index < 0 ? title : (index + 1) + '. ' + title, ...fields].join(' · ')
}
function reset(path?: string[]) {
  return props.run(async () => {
    await manageLink(confirm.value === 'detach' && !path, path)
    confirm.value = undefined
  })
}
</script>

<template>
  <div class="distribution">
    <div class="layout-actions">
      <button :disabled="busy" @click="distribute">{{ vt('Отправить на экраны') }}</button>
      <span v-if="!selectedMobile && following.length" class="helper">
        {{ vt('Связанные экраны') }} · {{ following.map(d => d.name).join(', ') }}
      </span>
      <span v-else-if="selectedMobile && !link" class="helper">{{ vt('Независимая раскладка') }}</span>
    </div>
    <details v-if="link" class="linked">
      <summary>{{ vt('Шаблон') }} · {{ link.name }} · {{ vt('Свои настройки') }} ({{ link.overrides.length }})</summary>
      <p class="helper">{{ vt('Правки на этом экране сохраняются при обновлении шаблона.') }}</p>
      <ul>
        <li v-for="path in link.overrides" :key="JSON.stringify(path)">
          <span>{{ describe(path) }}</span>
          <button :disabled="busy" @click="reset(path)">{{ vt('Вернуть как в шаблоне') }}</button>
        </li>
      </ul>
      <div v-if="!confirm" class="layout-actions">
        <button v-if="link.overrides.length" :disabled="busy" @click="confirm = 'reset'">{{ vt('Сбросить все правки') }}</button>
        <button :disabled="busy" @click="confirm = 'detach'">{{ vt('Отвязать от шаблона') }}</button>
      </div>
      <div v-else class="layout-actions">
        <span>{{ vt(confirm === 'reset' ? 'Заменить местные правки настройками шаблона?' : 'Оставить текущий вид и прекратить обновления из шаблона?') }}</span>
        <button class="primary" :disabled="busy" @click="reset()">{{ vt('Подтвердить') }}</button>
        <button :disabled="busy" @click="confirm = undefined">{{ vt('Отмена') }}</button>
      </div>
    </details>
    <dialog ref="dialog" class="detail-dialog" aria-labelledby="share-title">
      <header class="dialog-header">
        <h2 id="share-title">{{ vt('Отправить на экраны') }} · {{ layout.name }}</h2>
        <button class="icon-btn" :aria-label="vt('Закрыть')" @click="dialog?.close()">×</button>
      </header>
      <form @submit.prevent="submit">
        <p>{{ vt('На выбранных экранах появится новая активная раскладка. Прежние раскладки сохранятся.') }}</p>
        <label v-for="d in available" :key="d.id">
          <input v-model="selected" type="checkbox" :value="d.id" />
          {{ d.name }} · {{ d.id.slice(0, 6) }}
        </label>
        <template v-if="!selectedMobile">
          <div class="layout-actions">
            <button type="button" :aria-pressed="!linked" @click="linked = false">{{ vt('Независимая копия') }}</button>
            <button type="button" :aria-pressed="linked" @click="linked = true">{{ vt('Связанный шаблон') }}</button>
          </div>
          <p class="helper">{{ vt(linked ? 'Последующие изменения шаблона получат выбранные экраны.' : 'Каждый экран можно будет менять отдельно.') }}</p>
        </template>
        <template v-else>
          <label><input v-model="selected" type="checkbox" value="" />{{ vt('Сохранить как шаблон на ПК') }}</label>
          <p class="helper">{{ vt('Чтобы связать экраны, сохраните копию в «Шаблоны ПК» и отправьте её как связанный шаблон.') }}</p>
        </template>
        <button class="primary" :disabled="busy || !selected.length">{{ vt('Применить') }}</button>
      </form>
    </dialog>
  </div>
</template>

<style scoped>
.distribution { display: grid; gap: 10px; padding: 0 12px 12px; }
.helper { color: var(--muted); line-height: 1.5; }
.linked { overflow-wrap: anywhere; }
.linked summary { cursor: pointer; color: var(--lime); }
.linked ul { max-height: 220px; overflow-y: auto; margin: 10px 0; padding: 0; }
.linked li { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; padding: 6px 0; border-top: 1px solid var(--border); }
.detail-dialog { width: min(460px, 94vw); }
form { display: grid; gap: 14px; padding: 18px; max-height: 70vh; overflow-y: auto; }
form p { margin: 0; }
label { display: flex; gap: 8px; align-items: center; overflow-wrap: anywhere; }
button[aria-pressed=true] { border-color: var(--lime); color: var(--lime); }
</style>
