// 바탕화면 위젯 격자 계산. 칸 단위의 자리와 크기만 다루고 화면 픽셀은 모른다.

export interface Cell {
  x: number
  y: number
  w: number
  h: number
}

export interface Placed<T extends string = string> extends Cell {
  id: T
}

export interface Dims {
  cols: number
  rows: number
}

export const MAX_W = 4
export const MAX_H = 3

export const hit = (a: Cell, b: Cell): boolean => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h

const inside = (c: Cell, d: Dims): boolean => c.x >= 0 && c.y >= 0 && c.x + c.w <= d.cols && c.y + c.h <= d.rows

const clamp = (v: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, v))

export const clampSize = (w: number, h: number, d: Dims): { w: number; h: number } => ({
  w: clamp(Math.round(w), 1, Math.min(MAX_W, d.cols)),
  h: clamp(Math.round(h), 1, Math.min(MAX_H, d.rows)),
})

/** 빈 자리. near 가 있으면 가까운 순으로, 없으면 오른쪽 열 위부터 찾는다 */
export function findSpot(size: { w: number; h: number }, taken: Cell[], d: Dims, near?: { x: number; y: number }): { x: number; y: number } | null {
  const spots: { x: number; y: number }[] = []
  for (let x = d.cols - size.w; x >= 0; x--) for (let y = 0; y <= d.rows - size.h; y++) spots.push({ x, y })
  if (near) spots.sort((p, q) => Math.hypot(p.x - near.x, p.y - near.y) - Math.hypot(q.x - near.x, q.y - near.y))
  return spots.find((s) => !taken.some((t) => hit(t, { x: s.x, y: s.y, w: size.w, h: size.h }))) ?? null
}

/** 앞에 있는 것이 자리를 지킨다. 겹치거나 격자 밖인 것은 가까운 빈 칸으로 옮기고, 자리가 없으면 한 칸으로 줄여 보고, 그래도 없으면 결과에서 뺀다 */
export function settle<T extends string>(items: Placed<T>[], d: Dims): Placed<T>[] {
  const out: Placed<T>[] = []
  for (const it of items) {
    let c: Placed<T> = { ...it, ...clampSize(it.w, it.h, d) }
    if (!inside(c, d) || out.some((o) => hit(o, c))) {
      const near = it.x >= 0 && it.y >= 0 ? { x: it.x, y: it.y } : undefined
      let spot = findSpot(c, out, d, near)
      if (!spot) {
        c = { ...c, w: 1, h: 1 }
        spot = findSpot(c, out, d, near)
      }
      if (!spot) continue
      c = { ...c, ...spot }
    }
    out.push(c)
  }
  return out
}

/** 옮기거나 크기를 바꾼 위젯을 맨 앞에 두고 다시 놓는다. 자리가 없어 빠진 위젯은 저장된 값 그대로 남긴다 */
export function moved<T extends string>(items: Placed<T>[], changed: Placed<T>, d: Dims): Placed<T>[] {
  const placed = settle([changed, ...items.filter((i) => i.id !== changed.id)], d)
  const byId = new Map(placed.map((p) => [p.id, p]))
  return items.map((i) => byId.get(i.id) ?? i)
}
