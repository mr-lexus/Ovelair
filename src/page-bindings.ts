import keys from './page-keys.json'

export type WheelButton = { device: string; name: string; button: number }
export type PageBinding = string | WheelButton | null
export type PageBindings = [PageBinding, PageBinding]

export const pageActions = ['Предыдущая страница', 'Следующая страница'] as const
export const defaultPageBindings: PageBindings = ['PageUp', 'PageDown']

// Physical codes keep letter bindings independent of the current keyboard layout.
function allowed(key: string) {
  return Object.hasOwn(keys, key.replace(/^(Ctrl\+)?(Alt\+)?(Shift\+)?/, ''))
}
export function keyBinding(event: KeyboardEvent) {
  if (event.metaKey) return
  const key = [event.ctrlKey && 'Ctrl', event.altKey && 'Alt', event.shiftKey && 'Shift', event.code].filter(Boolean).join('+')
  if (allowed(key)) return key
}

export function bindingId(binding: PageBinding) {
  if (!binding) return ''
  if (typeof binding !== 'string') return binding.device + ':' + binding.button
  return binding.toLowerCase().split('+').map(part => part.trim()
    .replace(/^(control|commandorcontrol|commandorctrl|cmdorctrl|cmdorcontrol)$/, 'ctrl')
    .replace(/^key([a-z])$/, '$1').replace(/^digit(\d)$/, '$1')).sort().join('+')
}

export function bindingConflict(bindings: PageBindings, edit: string, visibility: string) {
  const used = [bindingId(edit), bindingId(visibility)]
  return bindings.some(binding => {
    const value = bindingId(binding)
    if (!value) return false
    if (used.includes(value)) return true
    used.push(value)
    return false
  })
}

export function validPageBindings(bindings: PageBindings) {
  return Array.isArray(bindings) && bindings.length === 2 && bindings.every(b =>
    b === null || (typeof b === 'string' ? allowed(b) :
      !!b && typeof b.device === 'string' && /^[a-f0-9]{32}$/.test(b.device) &&
      typeof b.name === 'string' && b.name.length <= 260 && Number.isInteger(b.button) && b.button >= 1 && b.button <= 128))
}
