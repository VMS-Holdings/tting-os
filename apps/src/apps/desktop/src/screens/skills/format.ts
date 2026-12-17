// 스킬 화면의 숫자 · 날짜 표기 (언어는 부르는 쪽이 준다: 시험이 화면 없이 돈다)

const SIZES = [1e9, 1e6, 1e3] as const
const UNITS = ['B', 'M', 'k'] as const

/** 토큰 수: `812` · `1.2k` · `340k` · `1.2M` */
export function formatTokens(n: number): string {
  const v = Math.max(0, Math.round(n))
  if (v < 1000) return String(v)
  let i = v >= SIZES[0] ? 0 : v >= SIZES[1] ? 1 : 2
  const x = v / SIZES[i]!
  let shown = x < 9.95 ? Math.round(x * 10) / 10 : Math.round(x)
  if (shown >= 1000 && i > 0) {
    i -= 1
    shown = 1
  }
  return `${shown}${UNITS[i]}`
}

export const approxTokens = (n: number): string => `~${formatTokens(n)}`

export const formatCount = (n: number, lang: string): string => Math.round(n).toLocaleString(lang)

const BYTE_UNITS = ['B', 'KB', 'MB', 'GB'] as const

export function formatBytes(n: number): string {
  let v = Math.max(0, n)
  let i = 0
  while (v >= 1024 && i < BYTE_UNITS.length - 1) {
    v /= 1024
    i += 1
  }
  return `${i === 0 || v >= 10 ? Math.round(v) : Math.round(v * 10) / 10} ${BYTE_UNITS[i]}`
}

const toDate = (iso: string): Date => new Date(iso.length === 10 ? `${iso}T00:00:00` : iso)

/** 날짜: 올해면 월 · 일, 아니면 연도까지 */
export function dayLabel(iso: string, lang: string, now = new Date()): string {
  const d = toDate(iso)
  if (Number.isNaN(d.getTime())) return ''
  const thisYear = d.getFullYear() === now.getFullYear()
  return d.toLocaleDateString(lang, thisYear ? { month: 'numeric', day: 'numeric' } : { year: 'numeric', month: 'numeric', day: 'numeric' })
}

const two = (n: number): string => String(n).padStart(2, '0')

/** 표와 제목이 쓰는 날짜 조각: 두 자리 월 · 일, 짧은 요일, 긴 날짜(`12월 17일`, 다른 해면 연도까지) */
export function dayParts(iso: string, lang: string, now = new Date()): { month: string; day: string; weekday: string; date: string } {
  const d = toDate(iso)
  const year = d.getFullYear() === now.getFullYear() ? undefined : 'numeric'
  return { month: two(d.getMonth() + 1), day: two(d.getDate()), weekday: d.toLocaleDateString(lang, { weekday: 'short' }), date: d.toLocaleDateString(lang, { year, month: 'long', day: 'numeric' }) }
}

/** 백틱으로 싼 말을 가른다. 홀수 번째가 코드다 */
export const splitCode = (text: string): string[] => text.split(/`([^`\n]+)`/)
