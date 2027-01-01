import { bindingId, validPageBindings, type PageBinding, type PageBindings } from './page-bindings'

// A device without a layout/widget pair follows the active layout.
export type PageTarget = { device: string; layout?: string; widget?: string }
export type PageRoute = {
  binding: NonNullable<PageBinding>
  step: -1 | 1
  targets: PageTarget[]
  sync: boolean
  swipe: boolean
}

export function sameTarget(a: PageTarget, b: PageTarget) {
  return a.device === b.device && a.layout === b.layout && a.widget === b.widget
}

export function unionTargets(first: PageTarget[], second: PageTarget[]) {
  return [...first, ...second].filter((target, i, all) =>
    all.findIndex(other => sameTarget(other, target)) === i)
}

export function swipeConflict(routes: PageRoute[]) {
  return routes.some((route, i) => route.swipe && routes.slice(0, i).some(other =>
    other.swipe && route.targets.some(a => a.device !== 'desktop' && other.targets.some(b =>
      a.device === b.device && (!a.widget || !b.widget || sameTarget(a, b))))))
}

export function validPageRoutes(routes: PageRoute[], bindings: PageBindings, edit: string, visibility: string) {
  const used = new Set([edit, visibility, ...bindings].map(bindingId))
  return Array.isArray(routes) && routes.every(r => {
    if (!r?.binding || !validPageBindings([r.binding, null]) ||
      (r.step !== -1 && r.step !== 1) || typeof r.sync !== 'boolean' || typeof r.swipe !== 'boolean' ||
      !Array.isArray(r.targets) || !r.targets.length ||
      !r.targets.every(t => typeof t?.device === 'string' && t.device &&
        ((t.layout === undefined && t.widget === undefined) ||
        (typeof t.layout === 'string' && t.layout && typeof t.widget === 'string' && t.widget)))) return false
    const key = bindingId(r.binding)
    if (used.has(key)) return false
    used.add(key)
    return true
  }) && !swipeConflict(routes)
}
