import { clamp, maxWidgetScale, minWidgetScale, type Extra, type Point, type Size } from './model'

// Coordinates here are in HUD units. Only the stored position is relative to the free space.
export type Box = Point & Size
export type Metrics = { area: Size; base: Size; safe?: number[] }
export type Grip = 'nw' | 'ne' | 'sw' | 'se' | 'n' | 'e' | 's' | 'w'
export type Marks = Partial<Point>

export function scaleLimit({ area, base }: Metrics) {
  return clamp(Math.min(area.width / base.width, area.height / base.height), minWidgetScale, maxWidgetScale)
}

export function usableArea(screen: Size, safe?: number[], edgeToEdge = false): Box {
  const [left, top, right, bottom] = safe ?? []
  if (!edgeToEdge && safe?.length === 4 && safe.every(n => n >= 0) &&
      left + right < screen.width && top + bottom < screen.height) {
    return { x: left, y: top, width: screen.width - left - right, height: screen.height - top - bottom }
  }
  return { x: 0, y: 0, width: screen.width, height: screen.height }
}

// Match hud/geometry.rs::axis. At least half of a small widget stays outside the cutout.
function origin(anchor: number, extent: number, screen: number, start = 0, end = 0) {
  const left = clamp(start, 0, screen * .45), right = clamp(end, 0, screen * .45)
  const space = screen - extent
  const keep = Math.min(extent / 2, screen - left - right)
  const min = Math.max(left + keep - extent, 0)
  return clamp(anchor * space, min, Math.max(min, Math.min(space, screen - right - keep)))
}

export function widgetBox(w: Extra, { area, base, safe }: Metrics): Box {
  const scale = Math.min(w.scale ?? 1, area.width / base.width, area.height / base.height)
  const width = w.frame ? Math.max(1, area.width * w.frame.width) : Math.min(area.width, base.width * scale)
  const height = w.frame ? Math.max(1, area.height * w.frame.height) : Math.min(area.height, base.height * scale)
  return {
    x: origin(w.at.x, width, area.width, safe?.[0], safe?.[2]),
    y: origin(w.at.y, height, area.height, safe?.[1], safe?.[3]),
    width, height,
  }
}

export function place(w: Extra, metrics: Metrics, pos: Point) {
  if (w.locked) return
  const { width, height } = widgetBox(w, metrics)
  // Keep the preferred alignment for later shrinking or rotation of a full-size widget.
  if (metrics.area.width - width > 1e-6) w.at.x = clamp(pos.x / (metrics.area.width - width))
  if (metrics.area.height - height > 1e-6) w.at.y = clamp(pos.y / (metrics.area.height - height))
}

export function setScale(w: Extra, scale: number) {
  if (w.locked) return
  delete w.frame
  w.scale = clamp(scale, minWidgetScale, maxWidgetScale)
}

function freeSize(w: Extra, area: Size, size: Size) {
  w.frame = { width: clamp(size.width, 1, area.width) / area.width, height: clamp(size.height, 1, area.height) / area.height }
}

export function proportions(w: Extra, metrics: Metrics, keep: boolean) {
  if (w.locked) return
  const box = widgetBox(w, metrics)
  if (keep) setScale(w, Math.min(box.width / metrics.base.width, box.height / metrics.base.height))
  else freeSize(w, metrics.area, box)
}

export function fit(w: Extra, metrics: Metrics, axis: keyof Size | 'screen') {
  if (w.locked) return
  const box = widgetBox(w, metrics)
  if (axis !== 'height') box.width = metrics.area.width
  if (axis !== 'width') box.height = metrics.area.height
  freeSize(w, metrics.area, box)
}

export function setDimension(w: Extra, metrics: Metrics, axis: keyof Box, value: number) {
  if (w.locked || !Number.isFinite(value)) return
  const box = widgetBox(w, metrics)
  if (axis === 'x' || axis === 'y') box[axis] = value
  else if (w.frame) freeSize(w, metrics.area, { ...box, [axis]: value })
  else setScale(w, value / metrics.base[axis])
  place(w, metrics, box)
}

type Snap = { line: number; delta: number }

function nearest(points: number[], lines: number[], threshold: number): Snap | undefined {
  let best: Snap | undefined
  for (const line of lines) {
    for (const point of points) {
      const delta = line - point
      if (Math.abs(delta) <= threshold && (!best || Math.abs(delta) < Math.abs(best.delta))) best = { line, delta }
    }
  }
  return best
}

export function snapLines(area: Size, others: Box[]) {
  return {
    x: [0, area.width / 2, area.width, ...others.flatMap(b => [b.x, b.x + b.width / 2, b.x + b.width])],
    y: [0, area.height / 2, area.height, ...others.flatMap(b => [b.y, b.y + b.height / 2, b.y + b.height])],
  }
}

// All deltas are from pointer-down, so a snapped edge can leave its guide even at low speed.
export function transform(w: Extra, metrics: Metrics, start: Box, delta: Point, grip: Grip | 'body',
  lines: ReturnType<typeof snapLines>, threshold: number): Marks {
  if (w.locked) return {}
  const { area, base } = metrics
  const west = grip.includes('w'), north = grip.includes('n')
  const move = grip === 'body'
  const horizontal = west || grip.includes('e'), vertical = north || grip.includes('s')
  const x = start.x + delta.x, y = start.y + delta.y
  const sx = nearest(move ? [x, x + start.width / 2, x + start.width] : horizontal ? [west ? x : x + start.width] : [],
    lines.x, threshold)
  const sy = nearest(move ? [y, y + start.height / 2, y + start.height] : vertical ? [north ? y : y + start.height] : [],
    lines.y, threshold)
  if (move) place(w, metrics, { x: x + (sx?.delta ?? 0), y: y + (sy?.delta ?? 0) })
  else {
    const width = start.width + (horizontal ? (delta.x + (sx?.delta ?? 0)) * (west ? -1 : 1) : 0)
    const height = start.height + (vertical ? (delta.y + (sy?.delta ?? 0)) * (north ? -1 : 1) : 0)
    const maxW = west ? start.x + start.width : area.width - start.x
    const maxH = north ? start.y + start.height : area.height - start.y
    if (w.frame) freeSize(w, area, { width: Math.min(width, maxW), height: Math.min(height, maxH) })
    else {
      // The stationary axis may already sit on a guide. Do not let it block resizing.
      const byWidth = Math.abs(delta.x) >= Math.abs(delta.y)
      const desired = byWidth ? width / base.width : height / base.height
      setScale(w, Math.min(desired, maxW / base.width, maxH / base.height))
    }
    const size = widgetBox(w, metrics)
    place(w, metrics, {
      x: west ? start.x + start.width - size.width : start.x,
      y: north ? start.y + start.height - size.height : start.y,
    })
  }
  const final = widgetBox(w, metrics)
  const aligned = (snap: Snap | undefined, at: number, size: number) =>
    snap && [at, at + size / 2, at + size].some(n => Math.abs(n - snap.line) < .001) ? snap.line : undefined
  return { x: aligned(sx, final.x, final.width), y: aligned(sy, final.y, final.height) }
}
