import type { Telemetry } from '../model'
import { catalog, type CatalogEntry, type WidgetSetting } from './catalog'

// AC and ACC share saved field IDs and layout options. Only change the presentation.
const overrides: Record<string, Pick<CatalogEntry, 'description'> & { title?: string }> = {
  'leaderboard': { description: 'В AC для таблицы с именами и временами нужен модуль Ovelair.' },
  'weather-pro': { description: 'Температура воздуха и асфальта за выбранный период, сцепление и ветер.' },
  'coolant': { title: 'Температура воздуха', description: 'AC передаёт температуру окружающего воздуха. Температура охлаждающей жидкости недоступна.' },
  'brake-life': { title: 'Пик температуры тормозов', description: 'Максимальная температура каждого тормоза за круг или за сессию. AC не передаёт толщину колодок и дисков.' },
  'tyre-sets': { title: 'Состав шин', description: 'Состав шин и номер круга с выезда из боксов или подключения.' },
  'electronics': { title: 'Электроника', description: 'Пороги TC и ABS, баланс тормозов (BB) и торможение двигателем (EB). Лампы получают сигналы срабатывания по UDP.' },
  'assist': { description: 'Лампы показывают срабатывания TC и ABS по локальному UDP. Состояние подключения видно в диагностике.' },
  'steering': { description: 'Направление и величина поворота руля.' },
  'damage': { description: 'Зоны повреждений машины по данным игры.' },
  'delta': { description: 'Разница с лучшим временем по данным AC.' },
  'lap': { description: 'Номер круга. Для проверки валидности включите модуль Ovelair.' },
  'position': { description: 'Позиция в гонке и интервалы до ближайших машин на трассе. Для интервалов нужен модуль Ovelair.' },
  'session': { description: 'Оставшееся время сессии по данным AC.' },
  'flags': { description: 'Текущий флаг в AC.' },
  'fuel-estimate': { description: 'Расход и запас хода появятся после полного круга с расходом топлива без заезда в боксы.' },
  'fuel-plan': { description: 'Расчёт дозаправки по среднему расходу за полные круги с учётом резерва.' },
  'conditions': { description: 'Температура воздуха и асфальта, сцепление трассы и скорость ветра.' },
  'radar': { description: 'Машины рядом с вами. Для получения координат включите модуль Ovelair в AC.' },
  'intervals': { description: 'Интервалы до ближайших машин после прохождения одной точки трассы. Нужен модуль Ovelair.' },
  'map': { description: 'Контур появится после полного круга без пит-стопа. Для показа соперников нужен модуль Ovelair.' },
  'dash-stint': { description: 'Температура воздуха и пиковая температура тормозов на каждой оси на всех страницах.' },
  'dash-thermal': { description: 'Температура каждого тормоза, температура воздуха и шкалы педалей на всех страницах.' },
  'dash-endurance-pro': { description: 'Топливо, запас хода, воздух, давление и температура шин, текущая и пиковая температура тормозов.' },
  'dash-control': { description: 'Обороты с лампами TC и ABS, электроника, педали, повреждения, воздух и топливо.' },
  'dash-braking': { description: 'Сравните срабатывания TC и ABS с графиком педалей и нагревом тормозов.' },
  'dash-battle': { description: 'Температура тормозов сейчас, пики за сессию и за круг, шкалы и график педалей.' },
  'dash-endurance': { description: 'Запас хода, остаток и расход топлива, температура воздуха и повреждения.' },
  'dash-pit': { description: 'Скорость, лимитер, топливо, давление шин, пиковые температуры тормозов и повреждения.' },
  'dash-race': { description: 'Скорость, передача, остаток топлива, температура воздуха и электроника.' },
}

function settings(entry: CatalogEntry): readonly WidgetSetting[] {
  switch (entry.key) {
    case 'weather-pro': return entry.settings.map(s => s.key === 'showWeather' ? { ...s, label: 'Скорость ветра' } : s)
    case 'coolant': return []
    case 'brake-life': return [{
      key: 'part', type: 'select', label: 'Период', default: 'pads',
      choices: [{ value: 'pads', label: 'Весь заезд' }, { value: 'discs', label: 'Текущий круг' }],
    }]
    case 'tyre-sets': return entry.settings.map(s => ({ ...s, label: 'Показывать круг серии' }))
    case 'electronics': return entry.settings.map(s => ({ ...s, label: 'Показывать торможение двигателем' }))
    default: return entry.settings
  }
}

export const acWidgets: ReadonlyMap<string, CatalogEntry> = new Map(catalog.map(entry => [
  entry.key, { ...entry, ...overrides[entry.key], settings: settings(entry) },
]))

export function acPreview(data: Telemetry): Telemetry {
  if (data.phase !== 'demo' || !data.sample || data.sample.ac) return data
  return {
    ...data,
    sample: {
      ...data.sample,
      coolantC: null, padMm: null, discMm: null, currentTyreSet: null, strategyTyreSet: null,
      tcLevel: null, absLevel: null, tcCut: null, engineMap: null, grip: null, rain: null,
      ac: {
        udp: true, plugin: true, tcLimitPct: 7, absLimitPct: 14, brakeBiasPct: 58.5, engineBrake: 2,
        compound: 'Semislicks (SM)', stintLap: 4, gripPct: 97.5, windMs: 2.4,
        peakBrakeC: [690, 710, 538, 543], lapPeakBrakeC: [575, 592, 448, 459],
      },
    },
  }
}
