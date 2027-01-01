import { ref, type InjectionKey, type Ref } from 'vue'
import english from './locales.en.json'

export type Locale = 'ru' | 'en'
export const browserLocale: Locale = navigator.language.toLowerCase().startsWith('ru') ? 'ru' : 'en'
export const locale = ref<Locale>(browserLocale)
export const hudLanguage: InjectionKey<Readonly<Ref<Locale>>> = Symbol('hudLanguage')
const messages: Record<string, string> = english

export function vt(message?: string): string {
  return message ? (locale.value === 'en' ? messages[message] ?? message : message) : ''
}

export function setLocale(value: Locale) {
  locale.value = value
  document.documentElement.lang = value
}

export function translatedError(value: unknown): string {
  const message = value instanceof Error ? value.message : String(value)
  if (locale.value === 'ru') return message
  if (messages[message]) return messages[message]
  const conflict = /^Горячая клавиша (.+?) недоступна(.*)$/.exec(message)
  if (conflict) return 'Shortcut ' + conflict[1] + ' unavailable' + conflict[2]
  const colon = message.indexOf(':')
  if (colon !== -1) {
    const key = messages[message.slice(0, colon)]
    if (key) return key + message.slice(colon)
  }
  return message
}
