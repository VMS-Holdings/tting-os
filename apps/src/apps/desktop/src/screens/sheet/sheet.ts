// 시트 앱의 순수 계산: CSV 읽기 · 쓰기와 칸 계산(=SUM · =AVG · =MAX · =MIN 의 범위 하나).
export type Grid = string[][]

/** CSV 를 줄과 칸으로. 따옴표 안의 쉼표 · 줄바꿈 · 겹따옴표("")를 지킨다 */
export function parseCsv(text: string): Grid {
  const rows: Grid = []
  let row: string[] = []
  let cell = ''
  let quoted = false
  for (let i = 0; i < text.length; i++) {
    const ch = text[i]!
    if (quoted) {
      if (ch === '"' && text[i + 1] === '"') {
        cell += '"'
        i++
      } else if (ch === '"') quoted = false
      else cell += ch
    } else if (ch === '"') quoted = true
    else if (ch === ',') {
      row.push(cell)
      cell = ''
    } else if (ch === '\n' || ch === '\r') {
      if (ch === '\r' && text[i + 1] === '\n') i++
      row.push(cell)
      rows.push(row)
      row = []
      cell = ''
    } else cell += ch
  }
  if (cell || row.length) {
    row.push(cell)
    rows.push(row)
  }
  return rows
}

const quote = (v: string): string => (/[",\n\r]/.test(v) ? `"${v.replaceAll('"', '""')}"` : v)

export const toCsv = (grid: Grid): string => grid.map((r) => r.map(quote).join(',')).join('\n') + (grid.length ? '\n' : '')

/** 모든 줄을 가장 긴 줄의 칸 수로 맞춘다. 비어 있으면 한 칸 */
export function squared(grid: Grid): Grid {
  const width = Math.max(1, ...grid.map((r) => r.length))
  const rows = grid.length ? grid : [[]]
  return rows.map((r) => [...r, ...Array<string>(width - r.length).fill('')])
}

/** 0 → A, 25 → Z, 26 → AA */
export function colName(i: number): string {
  let n = i
  let out = ''
  do {
    out = String.fromCharCode(65 + (n % 26)) + out
    n = Math.floor(n / 26) - 1
  } while (n >= 0)
  return out
}

const colIndex = (name: string): number => [...name.toUpperCase()].reduce((n, ch) => n * 26 + ch.charCodeAt(0) - 64, 0) - 1

const FORMULA = /^=(SUM|AVG|MAX|MIN)\(([A-Z]+)(\d+):([A-Z]+)(\d+)\)$/i
const MAX_DEPTH = 8

/** 칸에 보일 값. 수식이 아니면 적힌 글 그대로, 모르는 수식은 `#?`, 서로 물린 수식은 `#∞` */
export function shownCell(grid: Grid, r: number, c: number, depth = 0): string {
  const raw = (grid[r]?.[c] ?? '').trim()
  if (!raw.startsWith('=')) return raw
  if (depth > MAX_DEPTH) return '#∞'
  const m = FORMULA.exec(raw)
  if (!m) return '#?'
  const [c0, c1] = [colIndex(m[2]!), colIndex(m[4]!)].sort((a, b) => a - b) as [number, number]
  const [r0, r1] = [Number(m[3]) - 1, Number(m[5]) - 1].sort((a, b) => a - b) as [number, number]
  const nums: number[] = []
  for (let y = r0; y <= r1; y++)
    for (let x = c0; x <= c1; x++) {
      const v = shownCell(grid, y, x, depth + 1)
      if (v === '#∞') return v
      const n = Number(v)
      if (v !== '' && Number.isFinite(n)) nums.push(n)
    }
  if (!nums.length) return '0'
  const sum = nums.reduce((a, b) => a + b, 0)
  const fn = m[1]!.toUpperCase()
  const out = fn === 'SUM' ? sum : fn === 'AVG' ? sum / nums.length : fn === 'MAX' ? Math.max(...nums) : Math.min(...nums)
  return String(Math.round(out * 100) / 100)
}
