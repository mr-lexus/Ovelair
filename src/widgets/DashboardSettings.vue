<script setup lang="ts">
import { vt } from '../i18n'
import { computed, ref } from 'vue'
import type { Options } from './addons'
import type { Extra, HudTheme } from '../model'
import { panelStyles } from './catalog'
import { widgetTitle } from '../layout-presets'
import { addDashboardCell, dashboardRows, dashboardWidgets, fits, type Dashboard, type DashboardCell } from './dashboard'
import WidgetOptions from './WidgetOptions.vue'

const props = defineProps<{ dashboard: Dashboard; options: Options; editor?: boolean; panel: Extra; theme?: HudTheme }>()
const selected = ref(props.dashboard.cells[0]?.id ?? '')
const cell = computed(() => props.dashboard.cells.find((item) => item.id === selected.value))
const choice = ref('speed')
const notice = ref('')
const dragged = ref('')

function add() {
  const id = addDashboardCell(props.dashboard, choice.value)
  if (id) {
    selected.value = id
    notice.value = ''
  } else notice.value = 'Свободных ячеек нет'
}
function change(target: DashboardCell, patch: Partial<DashboardCell>) {
  if (fits(props.dashboard, { ...target, ...patch })) {
    Object.assign(target, patch)
    notice.value = ''
  } else notice.value = 'Ячейка занята или выходит за пределы панели'
}
function changeColumns(event: Event) {
  const input = event.target as HTMLSelectElement
  const columns = Number(input.value)
  if (props.dashboard.cells.every((item) => item.column + item.width - 1 <= columns)) {
    props.dashboard.columns = columns
    notice.value = ''
  } else {
    input.value = String(props.dashboard.columns)
    notice.value = 'Сначала переместите поля в свободные колонки'
  }
}
function drop(column: number, row: number) {
  const item = props.dashboard.cells.find((candidate) => candidate.id === dragged.value)
  if (item) change(item, { column, row })
  dragged.value = ''
}
function nudge(event: KeyboardEvent, item: DashboardCell) {
  const direction: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1],
  }
  const delta = direction[event.key]
  if (!delta) return
  event.preventDefault()
  event.stopPropagation()
  change(item, { column: item.column + delta[0], row: item.row + delta[1] })
}
function remove() {
  props.dashboard.cells = props.dashboard.cells.filter((item) => item.id !== selected.value)
  selected.value = props.dashboard.cells[0]?.id ?? ''
  notice.value = ''
}
</script>

<template>
  <section class="dashboard-settings" :class="{ 'builder-grid-room': editor }">
    <h3 v-if="!editor">{{ vt('Конструктор панели') }}</h3>
    <label class="panel-style">{{ vt('Оформление панели') }}
      <select :value="options.panelStyle ?? 'theme'" @change="options.panelStyle = ($event.target as HTMLSelectElement).value">
        <option v-for="item in panelStyles" :key="item.value" :value="item.value">{{ vt(item.label) }}</option>
      </select>
    </label>
    <label>{{ vt('Колонки') }}
      <select :value="dashboard.columns" @change="changeColumns">
        <option v-for="count in 4" :key="count" :value="count">{{ count }}</option>
      </select>
    </label>
    <div class="layout-grid" :style="{ gridTemplateColumns: 'repeat(' + dashboard.columns + ', minmax(0, 1fr))' }">
      <template v-for="row in dashboardRows" :key="row">
        <span v-for="column in dashboard.columns" :key="column" aria-hidden="true"
          :style="{ gridRow: row, gridColumn: column }" @dragover.prevent @drop.prevent="drop(column, row)" />
      </template>
      <button v-for="item in dashboard.cells" :key="item.id" type="button" draggable="true"
        :aria-pressed="item.id === selected" :title="widgetTitle(item.key)"
        :style="{ gridRow: item.row + '/ span ' + item.height, gridColumn: item.column + '/ span ' + item.width }"
        @click="selected = item.id" @keydown="nudge($event, item)" @dragover.prevent @drop.prevent="drop(item.column, item.row)"
        @dragstart="(e) => { selected = item.id; dragged = item.id; e.dataTransfer?.setData('text/plain', item.id) }"
        @dragend="dragged = ''">{{ widgetTitle(item.key) }}</button>
    </div>
    <div class="dashboard-add">
      <select v-model="choice" :aria-label="vt('Поле для добавления')">
        <option v-for="entry in dashboardWidgets" :key="entry.key" :value="entry.key">{{ widgetTitle(entry.key) }}</option>
      </select>
      <button type="button" @click="add">{{ vt('Добавить поле') }}</button>
    </div>
    <p v-if="notice" role="status" class="helper">{{ vt(notice) }}</p>
    <template v-if="cell">
      <label>{{ vt('Ширина поля') }}
        <select :value="cell.width" @change="(e) => { const input = e.target as HTMLSelectElement; change(cell!, { width: Number(input.value) }); input.value = String(cell!.width) }">
          <option v-for="n in dashboard.columns" :key="n" :value="n">{{ n }}</option>
        </select>
      </label>
      <label>{{ vt('Высота поля') }}
        <select :value="cell.height" @change="(e) => { const input = e.target as HTMLSelectElement; change(cell!, { height: Number(input.value) }); input.value = String(cell!.height) }">
          <option v-for="n in dashboardRows" :key="n" :value="n">{{ n }}</option>
        </select>
      </label>
      <details><summary>{{ vt('Настройка поля') }}</summary>
        <WidgetOptions :key="cell.id" :widget-key="cell.key" :options="cell.options" :panel="panel" :theme="theme" />
      </details>
      <button type="button" class="text-btn danger" @click="remove">{{ vt('Удалить поле') }}</button>
    </template>
  </section>
</template>

<style scoped>
.dashboard-settings h3 { font-size: 14px; margin: 10px 0 6px; }
.layout-grid { display: grid; grid-auto-rows: 25px; gap: 3px; margin: 6px 0; }
.layout-grid span { border: 1px dashed var(--border); border-radius: 4px; }
.layout-grid button { min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; padding: 2px 4px; font-size: 10px; }
.layout-grid button[aria-pressed=true] { border-color: var(--lime); color: var(--lime); }
.dashboard-add { display: grid; grid-template-columns: minmax(0,1fr) auto; gap: 4px; align-items: center; }
.dashboard-add select { max-width: 100%; }
</style>
