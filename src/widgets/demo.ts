import type { Signal, Telemetry } from '../model'
import type { Options } from './addons'
import type { Metrics, RaceData, TrackPoint } from './telemetry-types'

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

// Classification and track order intentionally differ. Car 18 is a lap down.
const drivers = [
  ['E. Costa', 91, 0, 106_102, 105_711], ['T. Varga', 27, 1190, 106_384, 105_826],
  ['N. Sato', 6, 2590, 107_516, 106_338], ['A. Novak', 32, 3730, 107_612, 106_705],
  ['K. Silva', 77, 4541, 107_284, 106_921], ['J. Berg', 4, 5790, 106_912, 106_404],
  ['M. Martin', 94, 8752, 107_982, 107_215], ['J. Cole', 18, 111_010, 110_428, 108_011],
] as const
const history: RaceData['history'] = [
  [36_984, 33_582, 38_034], [36_349, 33_018, 37_854], [36_210, 32_108, 38_041],
  [36_442, 32_731, 37_748], [36_582, 32_938, 37_591], [36_781, 32_641, 37_862],
].map(([a, b, c], i) => ({
  lap: i + 1, timeMs: a + b + c, sectorsMs: [a, b, c], valid: i !== 2,
  position: [8, 7, 7, 7, 6, 5][i], fuelLiters: [2.91, 2.92, 2.84, 2.75, 2.85, 2.77][i],
}))
const weather = [31, 31.7, 32, 32.8, 32.5, 33.2, 33.7, 33, 33.4, 34.2, 34].map((roadTempC, i) => ({
  ageSec: 300 - i * 30, roadTempC, airTempC: [25, 25.1, 25.3, 25.6, 25.7, 25.5, 25.6, 25.7, 25.9, 26, 26][i],
}))

function demoRace(time: number, run: number, fuelLiters: number, gapAheadMs: number): RaceData {
  const fuelToFinish = (11 - run) * 2.84
  return {
    trackName: 'Valle Marina', trackLengthM: 5264, sessionType: 'race', totalLaps: 17,
    remainingLaps: 11, estimatedLaps: null, sessionBestMs: 105_711, positionChange: 3,
    stintMs: 358_000 + Math.round(time % 112_000), pitMs: 28_317,
    tankCapacityLiters: 112, fuelToFinish, fuelToAdd: fuelToFinish - fuelLiters,
    averageLapMs: 107_427, consistencyMs: 599, bestSectorsMs: [36_349, 32_641, 37_591],
    history, weather,
    standings: drivers.map(([name, number, gap, lastLapMs, bestLapMs], i) => {
      const gapMs = i === 3 ? 4541 - gapAheadMs : gap
      const relativeMs = 4541 - gapMs + (i === 7 ? 107_000 : 0)
      return {
        id: i + 1, player: i === 4, name, number, position: i + 1, laps: i === 7 ? 5 : 6,
        lastLapMs, bestLapMs, inPit: i === 6, gapMs, lapDiff: i === 7 ? -1 : 0,
        relativeM: Math.round(relativeMs * .049), relativeMs,
      }
    }),
  }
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
  const fuelLiters = Math.max(0, 24.6 - run * 2.8)
  const gapAheadMs = 811 + Math.round(Math.sin(t * 0.36) * 120)
  const sample: Metrics = {
    race: demoRace(time, run, fuelLiters, gapAheadMs),
    suspensionMm: [18 + braking * 21, 21 + braking * 19, 48 - braking * 17, 44 - braking * 14],
    slipRatio: [-0.08 * brake, -0.09 * brake, 0.2 * throttle - 0.1 * brake, 0.17 * throttle - 0.1 * brake],
    coolantC: 85 + Math.sin(t * 0.24) * 3, padMm: [25, 25.2, 26, 26.1], discMm: [30, 30, 31, 31],
    currentTyreSet: 2, strategyTyreSet: 3,
    speedKmh, gear, rpm: 6100 + 1800 * (1 - turn), maxRpm: 8200,
    throttle, brake, clutch: Math.max(0, Math.sin(t * 2.3)) ** 9 * 0.18,
    steering,
    excessSteeringPct: t % 12 >= 8 ? Math.round(forceDrop * 85) : null,
    fuelLiters, fuelPerLap: 2.84, fuelLaps: 8.3 - run,
    pressurePsi: [26.5, 26.7, 26.3, 26.6], tyreTempC: [86, 89, 83, 87],
    brakeTempC: [410 + brake * 130, 426 + brake * 136, 368 + brake * 67, 386 + brake * 63],
    tcLevel: 4, tcCut: 2, absLevel: 3, engineMap: 1, damage: [0, 0, 0, 1, 0],
    currentLapMs: 37_281 + Math.round(time % 79_000), lastLapMs: 107_284, bestLapMs: 106_921,
    deltaMs: Math.round(Math.sin(t * 0.7) * 390), sector: 2, sectorMs: 32_731, lap: 7,
    validLap: t % 24 < 21, progress: (0.36 + run) % 1, position: 5,
    gapAheadMs, gapBehindMs: 1249,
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
