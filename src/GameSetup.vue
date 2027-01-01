<script setup lang="ts">
import { invoke, isTauri } from '@tauri-apps/api/core'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'

const props = defineProps<{ english: boolean }>()
const native = isTauri()
const t = (ru: string, en: string) => props.english ? en : ru

type State = 'missing' | 'install' | 'update' | 'create' | 'enable' | 'ready' | 'custom' | 'invalid' | 'documents' | 'access'
type Source = 'live' | 'waiting' | 'legacy' | 'denied' | 'unavailable'
type Target = { game: 'assettoCorsa' | 'competizione'; state: State; file: string | null }
type Status = { targets: Target[]; sources: Source[]; backups: string[] }

const status = ref<Status>()
const busy = ref(false)
const error = ref('')
const saved = ref(false)
const games = computed(() => (status.value?.targets ?? []).map((target, i) => ({
  ...target,
  acc: target.game === 'competizione',
  title: target.game === 'competizione' ? 'Assetto Corsa Competizione' : 'Assetto Corsa',
  source: status.value!.sources[i],
})))
const pending = computed(() => games.value.map(g =>
  g.source !== 'live' && ['install', 'update', 'create', 'enable'].includes(g.state)))

function description(state: State, acc: boolean) {
  switch (state) {
    case 'missing': return t('Игра не найдена. Выберите папку с исполняемым файлом игры.',
      'Game not found. Select the folder that contains the game executable.')
    case 'install': return t('Будет установлен модуль Ovelair.py для таблицы, радара и интервалов.',
      'Ovelair.py will be installed for standings, radar and gaps.')
    case 'update': return t('Установлен модуль Ovelair.py 2. Он будет обновлён до версии 3.',
      'Ovelair.py v2 is installed. It will be updated to v3.')
    case 'create': return t('Ovelair создаст broadcasting.json с портом 9000 и случайными паролями.',
      'Ovelair will create broadcasting.json with port 9000 and randomly generated passwords.')
    case 'enable': return t('Broadcasting отключён. Будет включён порт 9000. Действующие пароли сохранятся.',
      'Broadcasting is off. Port 9000 will be enabled. Existing passwords will be preserved.')
    case 'ready': return acc
      ? t('Broadcasting настроен.', 'Broadcasting is configured.')
      : t('Модуль Ovelair.py установлен.', 'Ovelair.py is installed.')
    case 'custom': return t('Найдена другая версия Ovelair.py. Сохраните её в другом месте и повторите проверку, если хотите установить версию из комплекта.',
      'A different Ovelair.py was found. To install the bundled version, move your file to a safe location and check again.')
    case 'invalid': return t('Формат файла не распознан. Проверьте его вручную. Ovelair сохранит файл без изменений.',
      'Unknown file format. Check this file manually. Ovelair will leave it unchanged.')
    case 'documents': return t('Windows не нашла папку «Документы». Проверьте её расположение.',
      'Windows could not find Documents. Check its location.')
    case 'access': return t('Нет доступа к файлу. Проверьте расположение папки и права доступа.',
      'File unavailable. Check the folder location and permissions.')
  }
}

function sourceName(source: Source) {
  switch (source) {
    case 'live': return t('Данные поступают', 'Receiving data')
    case 'legacy': return t('Устаревший модуль', 'Older module active')
    case 'denied': return t('Доступ отклонён', 'Access denied')
    case 'unavailable': return t('Источник недоступен', 'Source unavailable')
    default: return t('Нет свежих данных', 'No recent data')
  }
}

const message = computed(() => {
  switch (error.value) {
    case 'folder': return t('В выбранной папке нет исполняемого файла этой игры.', 'The selected folder does not contain this game’s executable.')
    case 'picker': return t('Не удалось открыть окно выбора папки.', 'Could not open the folder picker.')
    case 'changed': return t('Список изменений устарел. Проверьте файлы ещё раз.', 'The files have changed. Check them again before setup.')
    case 'backup': return t('Не удалось создать резервную копию. Игровые файлы не изменены.', 'Could not back up a file. Game files were not changed.')
    case 'write': return t('Настройка отменена. Закройте игры и проверьте доступ к файлам.', 'Setup rolled back. Close the games and check file permissions.')
    case 'restore': return t('Не удалось отменить все изменения. Проверьте файлы и восстановите их из копий вручную.',
      'Some changes could not be rolled back. Check the files and restore the backups manually.')
    default: return t('Не удалось проверить файлы игры. Повторите проверку.', 'Could not inspect game files. Check again.')
  }
})

const read = (refresh: boolean) => invoke<Status>('game_setup_status', { refresh })
let tick: number
let sequence = 0

async function run(action: 'scan' | 'pick' | 'apply', acc = false) {
  if (busy.value) return
  busy.value = true
  sequence++
  error.value = ''
  saved.value = false
  try {
    if (action === 'pick' && !await invoke<boolean>('select_game_folder', { acc })) return
    if (action === 'apply') {
      status.value = await invoke<Status>('setup_games', { selected: pending.value })
      saved.value = true
    } else {
      status.value = await read(true)
    }
  } catch (reason) {
    error.value = String(reason)
    // Keep recovery paths visible even after an incomplete rollback.
    if (action === 'apply') status.value = await read(true).catch(() => undefined)
  } finally {
    busy.value = false
  }
}

onMounted(() => {
  if (!native) return
  void run('scan')
  tick = window.setInterval(async () => {
    if (busy.value || !status.value || document.hidden) return
    const id = ++sequence
    try {
      const current = await read(false)
      if (sequence === id) status.value = current
    } catch {
      if (sequence === id) error.value = 'read'
    }
  }, 1500)
})
onBeforeUnmount(() => window.clearInterval(tick))
</script>

<template>
  <section class="panel game-setup" :aria-busy="busy">
    <header class="panel-head">
      <h2>{{ t('Источники телеметрии', 'Telemetry sources') }}</h2>
      <button v-if="native" :disabled="busy" @click="run('scan')">{{ t('Проверить ещё раз', 'Check again') }}</button>
    </header>
    <p v-if="!native" class="notice helper">{{ t('Чтобы найти игры и настроить телеметрию, откройте Ovelair для Windows.',
      'Open Ovelair for Windows to find your games and configure telemetry.') }}</p>
    <p v-else-if="!status && busy" class="notice helper">{{ t('Поиск игр и проверка файлов…', 'Looking for games and checking files…') }}</p>
    <article v-for="game in games" :key="game.game">
      <div class="game-heading">
        <h3>{{ game.title }}</h3>
        <span class="source" :class="{ live: game.source === 'live' }">{{ sourceName(game.source) }}</span>
      </div>
      <p>{{ game.source === 'live' && game.state !== 'ready'
        ? t('Во время приёма данных файлы этой игры останутся без изменений.', 'No files for this game will change while data is arriving.')
        : description(game.state, game.acc) }}</p>
      <p v-if="game.state === 'ready' && game.source !== 'live'" class="helper">
        {{ game.acc
          ? t('После изменения настроек перезапустите ACC. Откройте виджет таблицы и начните заезд.',
            'Restart ACC after changing its settings. Open the standings widget and start a session.')
          : t('В лаунчере откройте «Настройки → Основные → Модули интерфейса», включите Ovelair и начните новый заезд.',
            'In the launcher go to Options → General → UI Modules, enable Ovelair and start a new session.') }}
      </p>
      <div class="location">
        <span v-if="game.file">{{ game.file }}</span>
        <button :disabled="busy" :aria-label="t('Выбрать папку', 'Choose folder') + ' · ' + game.title"
          @click="run('pick', game.acc)">{{ t('Выбрать папку', 'Choose folder') }}</button>
      </div>
    </article>
    <p v-if="error" class="notice warning" role="alert">{{ message }}</p>
    <p v-else-if="saved" class="notice" role="status">{{ t('Файлы подготовлены. Проверьте поступление данных в заезде.',
      'Files are ready. Verify data reception during a session.') }}</p>
    <div v-if="status?.backups.length" class="notice helper">
      <strong>{{ t('Резервные копии', 'Backups') }}</strong>
      <p v-for="path in status.backups" :key="path">{{ path }}</p>
    </div>
    <footer v-if="status">
      <p class="helper">{{ t('Перед заменой файла Ovelair создаст резервную копию в той же папке.',
        'Ovelair backs up each file in its own folder before replacing it.') }}</p>
      <button class="primary" :disabled="busy || !pending.includes(true) || error === 'restore' || error === 'read'" @click="run('apply')">
        {{ t('Настроить', 'Set up') }}
      </button>
    </footer>
  </section>
</template>

<style scoped>
.game-setup { font-size: 14px; line-height: 1.45; }
.game-setup article, .notice, .game-setup footer { padding: 14px 16px; }
.game-setup article { display: grid; gap: 7px; border-bottom: 1px solid var(--border); }
.game-heading, .location, .game-setup footer { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
.game-heading, .game-setup footer { justify-content: space-between; }
.source, .location { color: var(--muted); font-size: 12px; }
.live { color: var(--lime); }
.location span, .notice p { overflow-wrap: anywhere; user-select: text; }
.location span, .game-setup footer p { flex: 1 1 225px; }
.game-setup footer { background: var(--bg); }
.game-setup button { white-space: nowrap; }
</style>
