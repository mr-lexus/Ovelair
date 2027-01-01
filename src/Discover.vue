<script setup lang="ts">
import { computed, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { locale } from './i18n'
import { native } from './bridge'
const connected = () => navigator.onLine
const online = ref(connected())
const retry = ref(0)
const ru = computed(() => locale.value === 'ru')
const url = computed(() => (native ? 'https://mr-lexus.github.io/Ovelair/' : '/docs/') +
  'discover/' + (ru.value ? 'ru/' : '') + 'index.html')
function open() {
  if (native) void invoke('open_trainer', { russian: ru.value })
  else window.open('https://mr-lexus.github.io/SimGym/' + (ru.value ? 'ru/' : ''), '_blank', 'noopener,noreferrer')
}
</script>
<template>
  <section class="discover">
    <iframe v-if="online" :key="retry" :src="url" sandbox="" referrerpolicy="no-referrer" title="SimGym" />
    <p v-else>{{ ru ? 'Для загрузки страницы подключитесь к интернету.' : 'Connect to the internet to load this page.' }}</p>
    <footer>
      <button @click="online = connected(); retry++">{{ ru ? 'Загрузить снова' : 'Reload' }}</button>
      <button class="primary" @click="open">{{ ru ? 'Открыть SimGym' : 'Open SimGym' }} ↗</button>
    </footer>
  </section>
</template>
<style scoped>
.discover { display:grid; gap:14px; padding: 14px; border: 1px solid #303844; border-radius: 16px; background:#0b0e13 }
iframe { display:block; width:100%; height:clamp(335px,53vh,560px); border:none }
footer { display:flex; justify-content:space-between; gap:10px }
</style>
