// Explorer(디스크) 화면의 순수 계산: 내준 폴더 아래 자리의 경로 조각, 보일 줄, 크기 글, 고르기, 새 이름.
import type { DiskEntry } from '../../api-types'

/** 자리를 위에서부터 한 칸씩: `src/billing` → `src`, `src/billing` */
export function trail(dir: string): { name: string; dir: string }[] {
  const parts = dir.split('/').filter(Boolean)
  return parts.map((name, i) => ({ name, dir: parts.slice(0, i + 1).join('/') }))
}

export const childDir = (dir: string, name: string): string => (dir ? `${dir}/${name}` : name)

export const shown = (items: DiskEntry[], hidden: boolean): DiskEntry[] => (hidden ? items : items.filter((i) => !i.hidden))

const UNITS = ['byte', 'kilobyte', 'megabyte', 'gigabyte'] as const
const STEP = 1024

/** 사람이 읽는 크기. 1024 단위, 소수 한 자리 */
export function sizeText(bytes: number, lang: string): string {
  let n = bytes
  let u = 0
  while (n >= STEP && u < UNITS.length - 1) {
    n /= STEP
    u++
  }
  return new Intl.NumberFormat(lang, { style: 'unit', unit: UNITS[u], unitDisplay: 'short', maximumFractionDigits: u ? 1 : 0 }).format(n)
}

/** 같은 이름이 있으면 `이름 2`, `이름 3` … 가운데 비어 있는 첫 이름 (확장자는 지킨다) */
export function freeName(name: string, taken: readonly string[]): string {
  if (!taken.includes(name)) return name
  const dot = name.lastIndexOf('.')
  const [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, '']
  for (let n = 2; ; n++) {
    const next = `${stem} ${n}${ext}`
    if (!taken.includes(next)) return next
  }
}

export type Pick = 'one' | 'toggle' | 'range'

/** 누른 줄과 보조 키로 고른 것을 정한다. `anchor` 는 범위의 시작 */
export function picked(order: readonly string[], now: ReadonlySet<string>, anchor: string | null, name: string, how: Pick): Set<string> {
  if (how === 'toggle') {
    const next = new Set(now)
    if (!next.delete(name)) next.add(name)
    return next
  }
  const [a, b] = [order.indexOf(anchor ?? name), order.indexOf(name)]
  if (how === 'range' && a >= 0 && b >= 0) return new Set(order.slice(Math.min(a, b), Math.max(a, b) + 1))
  return new Set([name])
}

/** 화살표 키로 옮겨 갈 줄. 끝에서는 그 자리에 머문다 */
export function stepped(order: readonly string[], from: string | null, key: string, columns: number): string | null {
  if (!order.length) return null
  const at = from ? order.indexOf(from) : -1
  if (at < 0) return order[0]!
  const by = key === 'ArrowLeft' ? -1 : key === 'ArrowRight' ? 1 : key === 'ArrowUp' ? -columns : key === 'ArrowDown' ? columns : 0
  const to = at + by
  return order[to >= 0 && to < order.length ? to : at]!
}

export type FileApp = 'notepad' | 'doc' | 'sheet' | 'slide'

const BY_EXT: Record<string, FileApp> = { md: 'doc', markdown: 'doc', csv: 'sheet', txt: 'notepad', log: 'notepad', json: 'notepad', yml: 'notepad', yaml: 'notepad', toml: 'notepad', ini: 'notepad' }

/** 이 파일을 여는 기본 앱. 없으면 OS 의 기본 앱에 맡긴다 */
export function appFor(name: string): FileApp | null {
  const lower = name.toLowerCase()
  if (lower.endsWith('.slides.md')) return 'slide'
  const dot = lower.lastIndexOf('.')
  return dot > 0 ? (BY_EXT[lower.slice(dot + 1)] ?? null) : null
}
