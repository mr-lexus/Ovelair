import { Channel, invoke } from '@tauri-apps/api/core'
import { computed, ref } from 'vue'
import { frame, invalid, native, offlineEditing } from './bridge'
import { version } from '../package.json'

type Offer = { version: string; bytes: number; notes: string }
export const installed = version
const key = 'ovelair.update.channel'
const stored = localStorage.getItem(key)
export const channel = ref(stored === 'beta' || stored === 'stable' ? stored : version.includes('-') ? 'beta' : 'stable')
export const update = ref<Offer>()
export const state = ref('')
export const progress = ref(0)
export const busy = computed(() => ['checking', 'downloading', 'cancelling'].includes(state.value))
export const blocked = computed(() => invalid.value || frame.value.editing || offlineEditing.value ||
  ['live', 'paused', 'stale'].includes(frame.value.telemetry.phase))

export async function checkUpdates(manual = false) {
  if (!native || busy.value) return
  const previous = Number(localStorage.getItem('ovelair.update.last'))
  if (!manual && Date.now() - previous < 6 * 3600_000) return
  state.value = 'checking'
  try {
    update.value = await invoke<Offer | undefined>('check_update', { channel: channel.value })
    state.value = update.value ? 'available' : 'latest'
    localStorage.setItem('ovelair.update.last', String(Date.now()))
  } catch {
    state.value = 'network'
  }
}

export function changeChannel(next: string) {
  if (busy.value || (next !== 'beta' && next !== 'stable')) return
  channel.value = next
  localStorage.setItem(key, next)
  update.value = undefined
  void checkUpdates(true)
}

export async function install() {
  if (blocked.value || !update.value || busy.value) return
  const offer = update.value
  const pipe = new Channel<number>()
  pipe.onmessage = bytes => { progress.value = Math.min(100, Math.round(100 * bytes / offer.bytes)) }
  progress.value = 0
  state.value = 'downloading'
  try {
    await invoke('install_update', { progress: pipe, channel: channel.value, version: offer.version })
  } catch (e) {
    state.value = String(e) === 'cancel' ? 'cancelled' : String(e) === 'busy' ? 'busy' : 'failed'
  }
}
export async function cancelDownload() {
  state.value = 'cancelling'
  try { await invoke('cancel_update') } catch { state.value = 'failed' }
}
