// 반복 실행 시각: 화면은 내 시간대, 저장은 UTC (요일도 날짜가 넘어가면 같이 민다)
const DAY = 1440

/** 지금 시간대의 UTC 와의 차이 (분, 서울 = +540) */
const tzOffset = (d = new Date()) => -d.getTimezoneOffset()

function shift(weekdays: number[], by: number): number[] {
  return [...new Set(weekdays.map((w) => (((w + by) % 7) + 7) % 7))].sort()
}

export function toUtc(weekdays: number[], localMinute: number, offset = tzOffset()): { weekdays: number[]; at_minute: number } {
  const raw = localMinute - offset
  const by = Math.floor(raw / DAY)
  return { weekdays: shift(weekdays, by), at_minute: ((raw % DAY) + DAY) % DAY }
}

export function toLocal(weekdays: number[], utcMinute: number, offset = tzOffset()): { weekdays: number[]; minute: number } {
  const raw = utcMinute + offset
  const by = Math.floor(raw / DAY)
  return { weekdays: shift(weekdays, by), minute: ((raw % DAY) + DAY) % DAY }
}

export const fmtMinute = (m: number) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`
export const parseMinute = (s: string) => {
  const m = /^(\d{1,2}):(\d{2})$/.exec(s)
  return m ? Number(m[1]) * 60 + Number(m[2]) : null
}
