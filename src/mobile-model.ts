import initial from './mobile-default.json'
import presets from './mobile-presets.json'
import { copy, defaults, newLayout, parseConfig, type Config, type Layout } from './model'
import type { Locale } from './i18n'

export type MobileProfile = Pick<Config, 'activeLayoutId' | 'layouts' | 'units'> & { version: 1; locale: Locale }
export type LayoutLink = { template: string; name: string; overrides: string[][] }
export type MobileSaved = { revision: number; profile: MobileProfile; links?: Record<string, LayoutLink> }
type Device = { id: string; name: string }
type Link = Device & { transport: 'tcp' | 'bluetooth' }
type Connection = Link & { width: number; height: number; safe?: number[]; hz: number; bytesPerSecond: number }
type Request = Link & { code: string }
type PageState = { offset: number; offsets: Record<string, number> }
export type MobileStatus = {
  enabled: boolean
  port: number
  endpoints: { address: string; qr: string }[]
  bluetooth: boolean
  warning: string
  devices: Device[]
  requests: Request[]
  connections: Connection[]
  pages: Record<string, PageState>
}
export type ActiveMobile = MobileStatus & {
  pending: Request | null
  connected: Connection | null
  pageOffset: number
  offsets: Record<string, number>
}

export function activeMobile(status: MobileStatus, id: string): ActiveMobile {
  const pages = status.pages[id]
  return {
    ...status,
    pending: status.requests[0] ?? null,
    connected: status.connections.find(d => d.id === id) ?? null,
    pageOffset: pages?.offset ?? 0,
    offsets: pages?.offsets ?? {},
  }
}

// Use the existing editor and its validation without exposing desktop-only preferences.
export function editorConfig(profile: MobileProfile): Config {
  if (profile.version !== 1 || !profile.locale || !profile.layouts ||
      Object.values(profile.layouts).some(layout => layout.guideMode !== 'off')) {
    throw Error('Неверный формат мобильного профиля.')
  }
  const { activeLayoutId, layouts, units, locale } = profile
  return parseConfig({ ...defaults(), activeLayoutId, layouts, units, locale })
}

export function mobileProfile({ activeLayoutId, layouts, units, locale }: Config): MobileProfile {
  return { version: 1, activeLayoutId, layouts, units, locale: locale ?? 'ru' }
}

export function firstMobileProfile() {
  return mobileProfile(editorConfig(copy(initial) as MobileProfile))
}

// Both editors copy a preset into a fresh layout. Keep the saved profile
// independent of this catalog, including when a later release adds presets.
const instruments = initial.layouts.default as Layout
export const mobilePresets: Layout[] = [
  instruments,
  ...Object.values(presets).map(preset => ({ ...instruments, ...preset } as Layout)),
]

export function withLayout(profile: MobileProfile, source: Layout | undefined, name: string): MobileProfile {
  const layout: Layout = source ? copy(source) : { ...newLayout(name), theme: 'gt90', assistEnabled: false }
  layout.name = name.trim().slice(0, 64)
  layout.guideMode = 'off'
  const id = crypto.randomUUID()
  return { ...profile, activeLayoutId: id, layouts: { ...profile.layouts, [id]: layout } }
}

export function mobileScreen(device: ActiveMobile['connected'], portrait: boolean): { width: number; height: number; safe?: number[] } {
  if (device && device.width > 0 && device.height > 0) return { width: device.width, height: device.height, safe: device.safe }
  return portrait ? { width: 432, height: 960 } : { width: 960, height: 432 }
}
