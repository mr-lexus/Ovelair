import { browserLocale, locale, setLocale, type Locale } from './i18n'
import { computed, ref, shallowRef } from 'vue'
import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { demoData } from './widgets/demo'
import { nextPage, widgetByKey } from './widgets/catalog'
import { acWidgets } from './widgets/ac'
import {
  activeLayout,
  copy,
  defaults,
  initialFrame,
  parseConfig,
  type Config,
  type Frame,
} from './model'
export const native = isTauri()
export const frame = shallowRef(initialFrame())
export const originalAc = computed(() => frame.value.simulator === 'assettoCorsa' && !frame.value.demo)
export const displayWidgets = computed(() => originalAc.value ? acWidgets : widgetByKey)
export const config = ref(defaults())
export const revision = ref(0),
  ready = ref(false),
  error = ref(''),
  invalid = ref(false)
export const offlineEditing = ref(false)
type Saved = { revision: number; config: Config | null }
const previewKey = 'accoverlay.preview'
let systemLocale = browserLocale
function accept(saved: Saved) {
  if (saved.revision < revision.value) return
  const next = saved.config ? parseConfig(saved.config) : defaults()
  setLocale(next.locale ?? (saved.config ? 'ru' : systemLocale))
  if (!saved.config && locale.value === 'en') next.layouts.default.name = 'Default'
  if (!native && (config.value.activeLayoutId !== next.activeLayoutId ||
    JSON.stringify(activeLayout(config.value).extras) !== JSON.stringify(activeLayout(next).extras))) {
    frame.value = { ...frame.value, pageOffset: 0, pageOffsets: {} }
  }
  config.value = next
  revision.value = saved.revision
}
export async function start() {
  try {
    if (native) {
      systemLocale = await invoke<Locale>('get_system_locale')
      setLocale(systemLocale)
      await listen<Saved>('config-saved', (e) => {
        try {
          accept(e.payload)
        } catch (e) {
          invalid.value = true
          error.value = e instanceof Error ? e.message : String(e)
        }
      })
      accept(await invoke<Saved>('get_config'))
      const channel = new Channel<Frame>()
      channel.onmessage = next => { frame.value = next }
      await invoke('subscribe', { channel })
    } else {
      const raw = localStorage.getItem(previewKey)
      accept(raw ? JSON.parse(raw) : { revision: 0, config: null })
      let tick = 0
      setInterval(() => {
        if (!frame.value.demo) return
        frame.value = { ...frame.value, telemetry: demoData(tick++ * 40) }
      }, 40)
    }
    ready.value = true
  } catch (e) {
    invalid.value = true
    error.value = e instanceof Error ? e.message : String(e)
  }
}
export async function persist(value: Config, base = revision.value) {
  const clean = parseConfig({ ...copy(value), locale: value.locale ?? locale.value })
  if (invalid.value) throw Error('Сохранение заблокировано.')
  if (native)
    accept(
      await invoke<Saved>('save_config', { config: clean, revision: base }),
    )
  else {
    const raw = localStorage.getItem(previewKey)
    const previous = raw ? JSON.parse(raw) as Saved : undefined
    if ((previous?.revision ?? 0) !== base) throw Error('Профиль изменился. Откройте редактор заново.')
    if ((previous?.config?.version as number | undefined) === 1 && !localStorage.getItem(previewKey + '.v1'))
      localStorage.setItem(previewKey + '.v1', raw!)
    const saved = { revision: base + 1, config: clean }
    localStorage.setItem(previewKey, JSON.stringify(saved))
    accept(saved)
  }
}
export async function demo(enabled: boolean) {
  if (native) return invoke('set_demo', { enabled })
  const f = initialFrame()
  f.pageOffset = frame.value.pageOffset
  f.pageOffsets = frame.value.pageOffsets
  f.demo = enabled
  f.aspect = innerWidth / innerHeight
  f.viewportWidth = innerWidth
  if (enabled)
    f.telemetry = demoData(0)
  frame.value = f
}
export async function turnPage(step: number) {
  if (native) return invoke('turn_dashboard', { step })
  const pageOffsets = Object.fromEntries(Object.entries(frame.value.pageOffsets ?? {})
    .map(([id, offset]) => [id, nextPage(offset, step)]))
  frame.value = { ...frame.value, pageOffset: nextPage(frame.value.pageOffset, step), pageOffsets }
}
export function saveSteeringLog() {
  return invoke<string>('save_steering_log')
}
export async function edit() {
  if (native) return invoke('edit_overlay')
  frame.value = {
    ...frame.value,
    editing: true,
    aspect: innerWidth / innerHeight,
  }
}
export async function closeEditor() {
  if (offlineEditing.value) {
    offlineEditing.value = false
    return
  }
  if (native) return invoke('end_edit')
  frame.value = { ...frame.value, editing: false }
}
export async function action(fn: () => unknown) {
  error.value = ''
  try {
    await fn()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}
