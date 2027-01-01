export type Units = {
  speed: 'kmh' | 'mph'
  pressure: 'psi' | 'kpa'
  temperature: 'c' | 'f'
}

export const defaultUnits: Units = { speed: 'kmh', pressure: 'psi', temperature: 'c' }

export type TrackPoint = { x: number; y: number }
export type TrackPath = { id: number; points: TrackPoint[] }
export type RadarCar = TrackPoint & { id: number }
export type MapCar = RadarCar & { player: boolean }
export type Corners = [number | null, number | null, number | null, number | null]
type Sectors = [number | null, number | null, number | null]
export type RaceData = {
  analysis?: Record<string, unknown>
  trackName: string | null
  trackLengthM: number | null
  sessionType: string | null
  totalLaps: number | null
  remainingLaps: number | null
  sessionBestMs: number | null
  positionChange: number | null
  stintMs: number | null
  pitMs: number | null
  fuelToFinish: number | null
  fuelToAdd: number | null
  tankCapacityLiters: number | null
  estimatedLaps: number | null
  averageLapMs: number | null
  consistencyMs: number | null
  bestSectorsMs: Sectors
  history: {
    lap: number
    timeMs: number | null
    sectorsMs: Sectors
    valid: boolean | null
    fuelLiters: number | null
    position: number | null
  }[]
  weather: { ageSec: number; airTempC: number | null; roadTempC: number | null }[]
  standings: {
    id: number
    player: boolean
    name: string | null
    number: number | null
    position: number | null
    laps: number | null
    lastLapMs: number | null
    bestLapMs: number | null
    inPit: boolean | null
    gapMs: number | null
    lapDiff: number | null
    relativeM: number | null
    relativeMs: number | null
  }[]
}

export type Metrics = {
  race?: RaceData | null
  ac?: {
    udp: boolean
    plugin: boolean
    tcLimitPct: number | null
    absLimitPct: number | null
    brakeBiasPct: number | null
    engineBrake: number | null
    compound: string
    stintLap: number | null
    gripPct: number | null
    windMs: number | null
    peakBrakeC: Corners
    lapPeakBrakeC: Corners
  }
  suspensionMm?: Corners | null
  slipRatio?: Corners | null
  coolantC?: number | null
  padMm?: Corners | null
  discMm?: Corners | null
  currentTyreSet?: number | null
  strategyTyreSet?: number | null
  speedKmh: number | null
  gear: number | null
  rpm: number | null
  maxRpm: number | null
  throttle: number | null
  brake: number | null
  clutch: number | null
  steering: number | null
  excessSteeringPct?: number | null
  fuelLiters: number | null
  fuelPerLap: number | null
  fuelLaps: number | null
  pressurePsi: Corners | null
  tyreTempC: Corners | null
  brakeTempC: Corners | null
  tcLevel: number | null
  tcCut: number | null
  absLevel: number | null
  engineMap: number | null
  damage: [number | null, number | null, number | null, number | null, number | null] | null
  currentLapMs: number | null
  lastLapMs: number | null
  bestLapMs: number | null
  deltaMs: number | null
  sector: number | null
  sectorMs: number | null
  lap: number | null
  validLap: boolean | null
  progress: number | null
  position: number | null
  gapAheadMs: number | null
  gapBehindMs: number | null
  sessionMs: number | null
  flag: string | null
  pitLimiter: boolean | null
  inPitLane: boolean | null
  mandatoryPits: number | null
  airTempC: number | null
  roadTempC: number | null
  grip: string | null
  rain: string | null
  radar: RadarCar[] | null
  cars: MapCar[] | null
}
