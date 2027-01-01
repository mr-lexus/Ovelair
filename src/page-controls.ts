import { invoke } from '@tauri-apps/api/core'
import { action, config, frame, native, turnPage } from './bridge'
import { defaultPageBindings, keyBinding } from './page-bindings'
import { isCockpit, nextPage, overviewPage } from './widgets/catalog'

// Native wheel/game input runs in Rust. Key events while the settings window
// has focus use the same dispatcher without registering global page hotkeys.
export function routePageKey(event: KeyboardEvent) {
  if (event.defaultPrevented || (event.target as HTMLElement)?.closest?.(
    'input,select,textarea,dialog,[contenteditable=true]')) return
  const key = keyBinding(event)
  if (!key) return
  const { activeLayoutId, layouts, pageBindings, pageRoutes } = config.value
  const common = (pageBindings ?? defaultPageBindings).indexOf(key)
  const route = pageRoutes?.find(r => r.binding === key)
  if (!route && common < 0) return
  event.preventDefault()
  if (event.repeat) return
  if (native) return void action(() => invoke('press_page_key', { key }))

  // Standalone browser preview has no hardware devices.
  const panels = (layouts[activeLayoutId]?.extras ?? []).filter(w => w.enabled !== false && isCockpit(w.key))
  if (!panels.length) return
  if (!route) return void action(() => turnPage(common ? 1 : -1))
  const selected = new Set(route.targets.flatMap(target => target.device !== 'desktop' ? [] :
    panels.filter(w => !target.widget || (target.layout === activeLayoutId && target.widget === w.id))))
  const pageOffsets = { ...frame.value.pageOffsets }
  let leader
  for (const w of selected) {
    const next = nextPage(pageOffsets[w.id] ?? frame.value.pageOffset, route.step)
    const start = Number(w.options.page ?? overviewPage)
    leader ??= nextPage(start, next)
    pageOffsets[w.id] = route.sync ? nextPage(leader, -start) : next
  }
  frame.value = { ...frame.value, pageOffsets }
}
