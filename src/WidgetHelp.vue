<script setup lang="ts">
import { computed, ref } from 'vue'
import { locale, vt } from './i18n'
import { config } from './bridge'
import { catalogCategories, widgetByKey } from './widgets/catalog'
import { acWidgets, acPreview } from './widgets/ac'
import { previewData } from './widgets/demo'
import WidgetPreview from './WidgetPreview.vue'

const props = defineProps<{ initial: string }>()
defineEmits<{ back: [] }>()
const t = (ru: string, en: string) => locale.value === 'en' ? en : ru
const selected = ref(props.initial || 'fuel-margin')
const query = ref('')
const category = ref('')
const ac = ref(false)
const widgets = computed(() => ac.value ? acWidgets : widgetByKey)
const matches = computed(() => [...widgets.value.values()].filter(item =>
  (!category.value || item.category === category.value) &&
  [item.key, item.title, item.description, ...item.settings.map(s => s.label)].some(text =>
    vt(text).toLowerCase().includes(query.value.toLowerCase().trim()))))
const current = computed(() => matches.value.find(w => w.key === selected.value) ?? matches.value[0])
const sample = computed(() => ac.value ? acPreview(previewData()) : previewData())
const advice = computed(() => {
  const item = current.value
  if (!item) return ''
  const key = item.key
  if (['grid','gates','markers'].includes(key)) return t('Сначала выставьте камеру. Используйте калибровку ниже для каждой машины.', 'Set your camera first. Follow the calibration guide below for each car.')
  if (key.startsWith('dash-')) return t('Добавьте панель в раскладку. В редакторе включите рамку ABS и TC, настройте цвет и толщину. При одновременном срабатывании виден цвет TC.', 'Add the panel to a layout. In the editor enable ABS and TC borders, then choose their colour and width. TC has priority if both are active.') +
    (item.cockpit ? t(' Назначьте кнопку руля для листания страниц.', ' Assign a wheel button to change pages.') : t(' В конструкторе выбирайте поля и меняйте размеры ячеек.', ' Choose fields and resize cells in the builder.'))
  if (['fuel-margin','fuel-plan','fuel-target','fuel-window','fuel-estimate','race-strategy','stint-limit'].includes(key))
    return t('Проедьте полный круг без дозаправки. Для прогноза до финиша нужны дистанция гонки или таймер и темп. При 30 л в баке, прогнозе 27,8 л и резерве 1 л баланс составит +1,2 л.', 'Complete a lap without refuelling. Finish estimates require race distance or a timer and pace. With 30 L on board, 27.8 L required and 1 L reserved, the margin is +1.2 L.')
  if (['speed-trap','corner-notes','pit-entry'].includes(key)) return t('Укажите название трассы с конфигурацией из виджета «Трасса» и точку в процентах круга. После смены трассы отметка скрывается.', 'Enter the track and layout name from Track info. Set the marker as a lap percentage. The marker is hidden on other layouts.')
  if (['radar','side-lights','map','closing-speed','intervals','clear-track'].includes(key)) return t('Для позиций машин в AC включите модуль Ovelair. Проверьте подключение в диагностике. Пропавшая метка не гарантирует свободную трассу.', 'Enable the Ovelair module for other cars in AC. Check the connection in Diagnostics. A missing marker does not guarantee clear track.')
  if (['brake-point','time-loss','racing-line','corner-speed','throttle-exit'].includes(key)) return t('Проедьте полный зачётный круг, затем повторите участок. Участки 1–20 делят круг на равные части по дистанции. Пропуски данных могут скрыть сравнение.', 'Set a complete valid reference lap, then drive through the section again. Sections 1–20 each cover 5% of the lap. Data gaps can hide the comparison.')
  if (['assist','assist-trace','electronics'].includes(key)) return t('Срабатывания поступают из физики ACC или локального UDP в AC. Установленный уровень системы сам по себе лампу не включает.', 'Interventions come from ACC physics or local AC UDP. A selected assist level alone does not light a warning.')
  if (['qualifying-exit','target-position'].includes(key)) return t('Откройте квалификацию. Для сравнения времени нужен зачётный круг и данные соперников.', 'Start qualifying. A time comparison needs a valid timed lap and rival timing data.')
  if (item.category === 'Гонка' || ['target-position','laps-led','race-feed','pit-rejoin','pit-visits'].includes(key))
    return t('Для полной таблицы настройте Broadcasting в ACC или модуль Ovelair в AC. При подключении в середине сессии учитываются только наблюдавшиеся события.', 'Set up ACC Broadcasting or the Ovelair module in AC for full standings. When joining late only observed events are counted.')
  if (item.category === 'Состояние машины') return t('FL и FR обозначают передние колёса, RL и RR задние. Задайте подходящие для автомобиля пороги. Единицы для числовых настроек указаны рядом с ними.', 'FL and FR are the front wheels, RL and RR the rear. Choose thresholds for your car. Each numeric setting indicates its input units.')
  if (item.category === 'Управление') return t('Сравните движение педалей и руля с показаниями в диагностике. Для накопления истории начните движение и проедьте круг.', 'Compare your pedal and steering inputs with Diagnostics. Drive a lap to populate the history.')
  return t('Выберите прибор в каталоге и нажмите «Добавить в HUD». Редактор позволяет настроить размер и расположение. Для истории нужны полные круги в одной сессии.', 'Select the instrument in the catalog and choose Add to HUD. Adjust size and position in the editor. History requires completed laps within a session.')
})
</script>
<template>
  <section class="panel handbook">
    <div class="top">
      <h2>{{ t('Справочник виджетов','Widget guide') }}</h2>
      <button v-if="initial" @click="$emit('back')">← {{ t('В каталог','Back to catalog') }}</button>
      <button v-for="game in ['ACC', 'AC']" :key="game" :aria-pressed="ac === (game === 'AC')" @click="ac = game === 'AC'">{{ game }}</button>
    </div>
    <div class="help-layout">
      <div>
        <input type="search" v-model="query" :placeholder="t('Найти прибор или настройку', 'Find a widget or setting')" :aria-label="t('Поиск по справке','Search help')" />
        <select v-model="category" :aria-label="t('Категория','Category')">
          <option value="">{{ t('Все категории','All categories') }}</option>
          <option v-for="name in catalogCategories" :value="name" :key="name">{{ vt(name) }}</option>
        </select>
        <div class="choices">
          <button v-for="item in matches" :key="item.key" :aria-pressed="item.key === current?.key" @click="selected = item.key">{{ vt(item.title) }}</button>
        </div>
      </div>
      <article v-if="current" :key="current.key">
        <small>{{ vt(current.category) }} · {{ ac ? 'AC' : 'ACC' }}</small>
        <h3>{{ vt(current.title) }}</h3>
        <WidgetPreview class="help-preview" :widget-key="current.key" :data="sample" :units="config.units" />
        <p>{{ vt(current.description) }}</p>
        <p>{{ advice }}</p>
        <details v-if="current.settings.length" open>
          <summary>{{ t('Исходные значения', 'Default settings') }}</summary>
          <div class="setting" v-for="opt in current.settings" :key="opt.key"><span>{{ vt(opt.label) }}</span>
            <b>{{ opt.type === 'boolean' ? opt.default ? t('Вкл.', 'On') : t('Выкл.', 'Off') : opt.type === 'select' ? vt(opt.choices.find(c => c.value === opt.default)?.label) : opt.default }}</b>
          </div>
        </details>
        <p class="missing">{{ t('Прочерк означает, что игра ещё не передала нужные значения. Проверьте источник в настройках на вкладке «Диагностика».','A dash means the required data is unavailable. Check the source in Settings under Diagnostics.') }}</p>
      </article>
      <p v-else>{{ t('Нет совпадений. Выберите другую категорию или измените запрос.', 'No results. Try a different category or search.') }}</p>
    </div>
  </section>
</template>
<style scoped>
.handbook { padding:18px; margin-bottom:16px }
.top,.setting { display:flex; align-items:center; gap:8px }
.top h2 { margin-right:auto }
.help-layout { display:grid; grid-template-columns: minmax(175px, 30%) 1fr; gap:20px; margin-top:16px }
.handbook input,.handbook select,.choices button { width:100%; margin-bottom:6px; min-width:0 }
.choices { overflow:auto; max-height:330px; padding-right:5px }
.choices button { text-align:left; height:auto; white-space:normal; padding:7px 10px }
.handbook button[aria-pressed=true] { border-color:var(--lime); color:var(--lime); background:#253127 }
article { min-width:0; line-height:1.55 }
article small { color:var(--lime) }
article h3 { font-size:21px; margin:4px 0 10px }
.help-preview { width:100%; height:130px; display:grid; place-items:center; overflow:hidden; background:#0b0e13; border-radius:12px }
.help-preview :deep(img) { height:126px; width:100%; object-fit:contain }
.setting { justify-content:space-between; padding:5px 0; border-bottom:1px solid #29313e }
.missing { font-size:13px; color:#abb7c4 }
summary { cursor:pointer; font-weight:600 }
</style>
