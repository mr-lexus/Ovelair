<script setup lang="ts">
import { vt } from '../i18n'
import { pageActions } from '../page-bindings'
import { cockpitPages, nextPage } from './catalog'

const props = defineProps<{ page: number; accent: string }>()
const emit = defineEmits<{ select: [index: number] }>()
</script>

<template>
  <div class="cockpit-tabs" :style="{ '--instrument': props.accent }" role="group" :aria-label="vt('Страницы панели')">
    <button type="button" :aria-label="vt(pageActions[0])" @click="emit('select', nextPage(page, -1))">‹</button>
    <button v-for="({ id, label }, i) in cockpitPages" :key="id" type="button"
      :aria-pressed="page === id" @click="emit('select', id)"><small>0{{ i + 1 }}</small> {{ vt(label) }}</button>
    <button type="button" :aria-label="vt(pageActions[1])" @click="emit('select', nextPage(page, 1))">›</button>
  </div>
</template>

<style scoped>
.cockpit-tabs { display: grid; grid-template-columns: 32px repeat(5, 1fr) 32px; gap: 5px; }
.cockpit-tabs button { padding: 8px 2px; font-size: 13px; }
.cockpit-tabs button:not([aria-pressed]) { font-size: 21px; line-height: 1; }
.cockpit-tabs small { font: 600 11px Bahnschrift, sans-serif; color: var(--muted); }
.cockpit-tabs [aria-pressed=true] { border-color: var(--instrument); box-shadow: inset 0 -2px var(--instrument); }
.cockpit-tabs [aria-pressed=true] small { color: var(--instrument); }
@media (max-width: 550px) { .cockpit-tabs small { display: none; } }
</style>
