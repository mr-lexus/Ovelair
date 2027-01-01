import { computed, ref, shallowRef } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { native } from './bridge'
import { nextPage } from './widgets/catalog'
import {
  activeMobile, editorConfig, firstMobileProfile, mobileScreen, type ActiveMobile, type MobileProfile, type MobileSaved, type MobileStatus,
} from './mobile-model'

export const mobileEditing = ref(false)
export const portrait = ref(false)
// Empty ID is the editable library on the PC. A connection change must not
// redirect an open editor, a pending write or a delayed preview to another panel.
export const selectedMobile = ref('')
export const mobileProfiles = shallowRef<Record<string, MobileSaved>>({})
export const mobileSaved = computed<MobileSaved | undefined>(() => mobileProfiles.value[selectedMobile.value])
export const mobileStatus = shallowRef<ActiveMobile>(activeMobile({
  enabled: false, port: 0, endpoints: [], bluetooth: false, warning: '', devices: [],
  requests: [], connections: [], pages: {},
}, ''))
export const mobileError = ref('')
export const screen = computed(() => mobileScreen(mobileStatus.value.connected, portrait.value))
const previewKey = 'ovelair.mobile.preview'
let picked = false

function accept(saved: MobileSaved, id = '') {
  if (id && !mobileStatus.value.devices.some(d => d.id === id)) return
  const prior = mobileProfiles.value[id]
  if (prior && saved.revision < prior.revision) return
  editorConfig(saved.profile)
  mobileProfiles.value = { ...mobileProfiles.value, [id]: saved }
  mobileError.value = ''
}

export function selectMobile(id: string) {
  picked = true
  selectedMobile.value = id
  mobileStatus.value = activeMobile(mobileStatus.value, id)
}

const loading = new Set<string>()
function status(value: MobileStatus) {
  let id = selectedMobile.value
  if (!mobileEditing.value) {
    if (id && !value.devices.some(d => d.id === id)) id = ''
    if (!picked && !id && value.connections.length) id = value.connections[0].id
    selectedMobile.value = id
  }
  mobileStatus.value = activeMobile(value, id)
  for (const device of value.devices) {
    if (!native || mobileProfiles.value[device.id] || loading.has(device.id)) continue
    loading.add(device.id)
    void invoke<MobileSaved>('get_mobile_profile', { deviceId: device.id })
      .then(saved => accept(saved, device.id)).catch(failed).finally(() => loading.delete(device.id))
  }
}

function browserProfile(): MobileSaved {
  const raw = localStorage.getItem(previewKey)
  return raw ? JSON.parse(raw) : { revision: 0, profile: firstMobileProfile() }
}

function failed(e: unknown) {
  mobileError.value = e instanceof Error ? e.message : String(e)
}

// Subscribe in the main window so that a pairing request is visible on any tab.
export async function startMobile() {
  try {
    if (native) {
      await listen<MobileStatus>('mobile-status', event => status(event.payload))
      await listen<{deviceId: string; saved: MobileSaved}>('mobile-profile-saved', event => {
        try { accept(event.payload.saved, event.payload.deviceId) } catch (e) { failed(e) }
      })
      status(await invoke<MobileStatus>('get_mobile_status'))
      accept(await invoke<MobileSaved>('get_mobile_profile'))
    } else {
      window.addEventListener('storage', event => {
        if (event.key !== previewKey) return
        try { accept(browserProfile()) } catch (e) { failed(e) }
      })
      accept(browserProfile())
    }
  } catch (e) { failed(e) }
}

export async function enableMobile(enabled: boolean) {
  status(await invoke<MobileStatus>('set_mobile_enabled', { enabled }))
}

export async function answerMobile({ id, code }: NonNullable<ActiveMobile['pending']>, accept: boolean, target?: string) {
  status(await invoke<MobileStatus>('approve_mobile', { id, code, accept, target: target || null }))
}

export async function renameMobile(id: string, name: string) {
  status(await invoke<MobileStatus>('rename_mobile', { id, name }))
}

export async function forgetMobile(id: string) {
  status(await invoke<MobileStatus>('revoke_mobile', { id }))
  const profiles = { ...mobileProfiles.value }
  delete profiles[id]
  mobileProfiles.value = profiles
}

export async function turnMobilePage(step: 1 | -1) {
  if (native) status(await invoke<MobileStatus>('turn_mobile_page', { step, deviceId: selectedMobile.value }))
  else mobileStatus.value = { ...mobileStatus.value, pageOffset: nextPage(mobileStatus.value.pageOffset, step) }
}

export async function distributeLayout(targets: string[], linked: boolean) {
  const deviceId = selectedMobile.value
  const revision = mobileSaved.value!.revision
  await invoke('distribute_mobile_layout', { deviceId, revision, targets, linked })
}

export async function manageLink(detach: boolean, path?: string[]) {
  const deviceId = selectedMobile.value
  const { profile, revision } = mobileSaved.value!
  accept(await invoke<MobileSaved>('manage_mobile_link', {
    deviceId, layoutId: profile.activeLayoutId, revision, detach, path: path ?? null,
  }), deviceId)
}

export async function saveMobile(profile: MobileProfile, revision: number) {
  editorConfig(profile)
  if (Object.keys(profile.layouts).length > 32) throw Error('Можно сохранить до 32 мобильных раскладок.')
  if (Object.values(profile.layouts).some(layout => (layout.extras?.length ?? 0) > 64))
    throw Error('В мобильную раскладку можно добавить до 64 виджетов.')
  if (native) {
    const deviceId = selectedMobile.value
    try {
      accept(await invoke<MobileSaved>('save_mobile_profile', { profile, revision, deviceId }), deviceId)
    } catch (e) {
      // Pick up a competing save even if its event is still in flight.
      try { accept(await invoke<MobileSaved>('get_mobile_profile', { deviceId }), deviceId) } catch (readError) { failed(readError) }
      throw e
    }
  } else {
    const previous = browserProfile()
    if (previous.revision !== revision) {
      accept(previous)
      throw Error('Мобильная раскладка изменилась на другом устройстве.')
    }
    const saved = { revision: revision + 1, profile }
    localStorage.setItem(previewKey, JSON.stringify(saved))
    accept(saved)
    mobileStatus.value = { ...mobileStatus.value, pageOffset: 0 }
  }
}

export async function previewMobile(profile: MobileProfile | null) {
  if (native) await invoke('preview_mobile_profile', {
    profile, deviceId: selectedMobile.value, revision: profile ? mobileSaved.value?.revision : null,
  })
}
