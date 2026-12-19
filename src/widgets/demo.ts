import type { Signal, Telemetry } from '../model'
import type { Options } from './addons'
import type { Metrics, TrackPoint } from './telemetry-types'

const TAU = Math.PI * 2

function circuit(progress: number): TrackPoint {
  const a = progress * TAU
  const radius = 1 + 0.20 * Math.sin(3 * a + 0.7) - 0.13 * Math.cos(5 * a - 0.8)
  return {
    x: 790 * radius * Math.cos(a) + 150 * Math.sin(2 * a),
    y: 445 * radius * Math.sin(a) - 130 * Math.cos(2 * a),
  }
}

// Synthetic circuit and telemetry are shared by static cards and the interactive demonstration.
const path = { id: 1, points: Array.from({ length: 121 }, (_, i) => circuit(i / 120)) }

export function cockpitSample(options?: Options, signal: Signal = 'tcActive') {
  const showAbs = options?.absBorder && (!options.tcBorder || signal === 'absActive')
  return previewData(showAbs ? 2200 : 3600)
}

// Keep the normally hidden warning visible in fixed previews, including dashboard cells.
export function previewData(ms = 3200) {
  const frame = demoData(ms)
  if (frame.sample) frame.sample.excessSteeringPct = 72
  return frame
}

export function demoData(ms = 3200): Telemetry {
  const time = Math.max(0, ms)
  const t = time / 1000
  const run = (t % 112) / 112
  const turn = Math.cos(t * 1.12) ** 4
  const braking = Math.max(0, Math.sin(t * 1.12 - 0.8)) ** 3
  const pulse = time % 4800
  const tcActive = (pulse >= 600 && pulse < 1050) || (pulse >= 3400 && pulse < 3880)
  const absActive = pulse >= 2050 && pulse < 2550
  const throttle = tcActive ? 0.85 : 1 - Math.max(0.08, braking)
  const brake = absActive ? 0.91 : braking * 0.66
  const speedKmh = 217 - 111 * turn + 9 * Math.sin(t * 1.4)
  const gear = Math.round(speedKmh / 41)
  const steering = 0.69 * Math.sin(t * 1.1) ** 3
  // Illustrate a drop and recovery while the wheel stays near maximum input.
  const forceDrop = Math.max(0, Math.min(1, (Math.abs(steering) - 0.45) / 0.18))
  const sample: Metrics = {
    suspensionMm: [18 + braking * 21, 21 + braking * 19, 48 - braking * 17, 44 - braking * 14],
    slipRatio: [-0.08 * brake, -0.09 * brake, 0.2 * throttle - 0.1 * brake, 0.17 * throttle - 0.1 * brake],
    coolantC: 85 + Math.sin(t * 0.24) * 3, padMm: [25, 25.2, 26, 26.1], discMm: [30, 30, 31, 31],
    currentTyreSet: 2, strategyTyreSet: 3,
    speedKmh, gear, rpm: 6100 + 1800 * (1 - turn), maxRpm: 8200,
    throttle, brake, clutch: Math.max(0, Math.sin(t * 2.3)) ** 9 * 0.18,
    steering,
    excessSteeringPct: t % 12 >= 8 ? Math.round(forceDrop * 85) : null,
    fuelLiters: Math.max(0, 24.6 - run * 2.8), fuelPerLap: 2.84, fuelLaps: 8.3 - run,
    pressurePsi: [26.5, 26.7, 26.3, 26.6], tyreTempC: [86, 89, 83, 87],
    brakeTempC: [410 + brake * 130, 426 + brake * 136, 368 + brake * 67, 386 + brake * 63],
    tcLevel: 4, tcCut: 2, absLevel: 3, engineMap: 1, damage: [0, 0, 0, 1, 0],
    currentLapMs: 37_281 + Math.round(time % 79_000), lastLapMs: 107_284, bestLapMs: 106_921,
    deltaMs: Math.round(Math.sin(t * 0.7) * 390), sector: 2, sectorMs: 32_731, lap: 7,
    validLap: t % 24 < 21, progress: (0.36 + run) % 1, position: 5,
    gapAheadMs: 811 + Math.round(Math.sin(t * 0.36) * 120), gapBehindMs: 1249,
    sessionMs: Math.max(0, 763_000 - (time % 763_000)),
    flag: t % 9 < 5 ? 'Жёлтый флаг · сектор 2' : 'Нет флага', pitLimiter: t % 12 < 6,
    inPitLane: t % 12 < 8, mandatoryPits: 1,
    airTempC: 26, roadTempC: 34, grip: 'Оптимально', rain: 'Сухо',
    radar: [
      { id: 2, x: -3.1 + 0.5 * Math.sin(t), y: 1.2 + 1.5 * Math.cos(t) },
      { id: 3, x: 4 - 1.6 * Math.cos(t * 0.8), y: -8 + Math.sin(t) * 3 },
      { id: 4, x: 1 + Math.sin(t * 0.7), y: 12 + Math.cos(t) * 3 },
    ],
    cars: [
      { ...circuit(run), id: 1, player: true },
      { ...circuit(run + 0.025), id: 2, player: false },
      { ...circuit(run - 0.04), id: 3, player: false },
      { ...circuit(run + 0.22), id: 4, player: false },
      { ...circuit(run + 0.34), id: 5, player: false },
    ],
  }
  return {
    phase: 'demo', carModel: 'demo_gt3', tcActive, absActive, lastRiseMs: null,
    received: 0, skipped: 0, maxIntervalMs: 0,
    sample, sampleMs: time, sourceEpoch: 0, trackPathId: path.id, trackPath: path,
  }
}
