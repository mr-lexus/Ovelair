<script setup lang="ts">
import { locale } from './i18n'
import { native } from './bridge'
import { installed, state, update, channel, changeChannel, progress, checkUpdates, busy, blocked, install, cancelDownload } from './updates'
const t = (ru: string, en: string) => locale.value === 'en' ? en : ru
const messages: Record<string, [string, string]> = {
  latest: ['Новых версий нет.', 'You are up to date.'],
  checking: ['Проверяем выпуск…', 'Checking for updates…'],
  network: ['Канал временно недоступен. Повторите проверку позже.', 'Channel unavailable. Try again later.'],
  cancelled: ['Скачивание отменено.', 'Download cancelled.'],
  failed: ['Не удалось проверить или установить пакет. Проверьте соединение и повторите.', 'Could not verify or install the package. Check your connection and retry.'],
  busy: ['Завершите заезд и сохраните правки перед установкой.', 'Finish driving and save your changes first.'],
}
</script>
<template>
  <section class="panel update-panel">
    <h2>Ovelair <small>v{{ installed }}</small></h2>
    <p>{{ t('Программа проверяет GitHub при запуске. Выберите канал для этого компьютера.', 'Ovelair checks GitHub at startup. Choose the channel for this PC.') }}</p>
    <div>
      <select :value="channel" :disabled="busy" :aria-label="t('Канал', 'Channel')" @change="changeChannel(($event.target as HTMLSelectElement).value)">
        <option value="stable">{{ t('Стабильный', 'Stable') }}</option>
        <option value="beta">Beta</option>
      </select>
      <button :disabled="busy || !native" @click="checkUpdates(true)">{{ t('Проверить обновления','Check for updates') }}</button>
    </div>
    <template v-if="update">
      <h3>v{{ update.version }} · {{ (update.bytes / 1048576).toFixed(1) }} MB</h3>
      <p class="notes">{{ update.notes }}</p>
      <p>{{ t('Установщик проверит подпись и перезапустит Ovelair. Раскладки останутся на месте.', 'Ovelair will verify the signature, install and restart. Layouts are preserved.') }}</p>
      <div v-if="state === 'downloading' || state === 'cancelling'">
        <progress :value="progress" max="100"/> {{ progress }}%
        <button @click="cancelDownload">{{ t('Отменить', 'Cancel') }}</button>
      </div>
      <button v-else class="primary" :disabled="blocked || busy" @click="install">{{ t('Обновить','Update') }}</button>
    </template>
    <p role="status">{{ blocked && update ? t(...messages.busy) : messages[state] ? t(...messages[state]) : '' }}</p>
  </section>
</template>
<style scoped>
.update-panel { padding: 22px; max-width: 720px }
.update-panel div { display: flex; align-items: center; gap: 12px; flex-wrap: wrap }
.update-panel small { color: #b4f779 }
.update-panel p { color: #b6c1cb; line-height: 1.55 }
.notes { white-space: pre-wrap }
progress { accent-color: #b4f779; flex: 1 }
</style>
