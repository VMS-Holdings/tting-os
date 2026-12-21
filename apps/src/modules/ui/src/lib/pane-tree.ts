// 패인 배치: 나눈 방향과 비율의 트리. 잎은 연 것의 이름(`chat:<세션>` · `files:<세션>` · `run:<id>` …)이고, 같은 것은 한 번만 연다.
export type PaneSide = 'left' | 'right' | 'top' | 'bottom'
export interface PaneLeaf {
  open: string
}
export interface PaneBranch {
  split: 'row' | 'col'
  sizes: number[]
  panes: PaneNode[]
}
export type PaneNode = PaneLeaf | PaneBranch

export interface PaneSize {
  w: number
  h: number
}
export interface PaneRect extends PaneSize {
  x: number
  y: number
}
/** 끌어서 크기를 바꾸는 경계. `path` 는 나눈 칸까지의 자리, `at` 은 그 안에서 몇 번째와 다음 사이 */
export interface PaneEdge {
  path: number[]
  at: number
  split: 'row' | 'col'
  rect: PaneRect
}

/** 패인 하나의 가장 작은 크기 (px) */
export const PANE_MIN: PaneSize = { w: 320, h: 200 }
/** 경계선 두께 (px) */
export const LINE = 1

export const isLeaf = (n: PaneNode): n is PaneLeaf => 'open' in n
export const paneLeaf = (open: string): PaneLeaf => ({ open })
export const paneLeaves = (n: PaneNode): string[] => (isLeaf(n) ? [n.open] : n.panes.flatMap(paneLeaves))
export const hasPane = (n: PaneNode, open: string) => paneLeaves(n).includes(open)

/** 자식이 하나 남은 칸은 풀고, 같은 방향으로 겹친 칸은 합친다 */
function branch(split: PaneBranch['split'], panes: PaneNode[], sizes: number[]): PaneNode {
  if (panes.length === 1) return panes[0]!
  const [outP, outS]: [PaneNode[], number[]] = [[], []]
  const sum = sizes.reduce((a, b) => a + b, 0) || 1
  panes.forEach((p, i) => {
    const s = sizes[i]! / sum
    if (!isLeaf(p) && p.split === split) p.panes.forEach((c, k) => (outP.push(c), outS.push(s * p.sizes[k]!)))
    else (outP.push(p), outS.push(s))
  })
  return { split, panes: outP, sizes: outS }
}

const mapLeaf = (n: PaneNode, f: (open: string) => PaneNode): PaneNode => (isLeaf(n) ? f(n.open) : branch(n.split, n.panes.map((p) => mapLeaf(p, f)), n.sizes))

/** `target` 옆에 새 패인을 연다 */
export function splitPane(n: PaneNode, target: string, open: string, side: PaneSide): PaneNode {
  const split = side === 'left' || side === 'right' ? 'row' : 'col'
  const first = side === 'left' || side === 'top'
  return mapLeaf(n, (o) => (o === target ? { split, sizes: [0.5, 0.5], panes: first ? [paneLeaf(open), paneLeaf(o)] : [paneLeaf(o), paneLeaf(open)] } : paneLeaf(o)))
}

/** 닫는다. 마지막 하나를 닫으면 null */
export function closePane(n: PaneNode, open: string): PaneNode | null {
  if (isLeaf(n)) return n.open === open ? null : n
  const kept = n.panes.map((p, i) => [closePane(p, open), n.sizes[i]!] as const).filter((x): x is readonly [PaneNode, number] => x[0] !== null)
  return kept.length ? branch(n.split, kept.map((k) => k[0]), kept.map((k) => k[1])) : null
}

export const replacePane = (n: PaneNode, target: string, open: string): PaneNode => mapLeaf(n, (o) => paneLeaf(o === target ? open : o))

export const swapPanes = (n: PaneNode, a: string, b: string): PaneNode => mapLeaf(n, (o) => paneLeaf(o === a ? b : o === b ? a : o))

/** 있던 패인을 떼어 `target` 옆에 끼운다 */
export function movePane(n: PaneNode, open: string, target: string, side: PaneSide): PaneNode {
  const rest = open === target ? null : closePane(n, open)
  return rest ? splitPane(rest, target, open, side) : n
}

/** 쓸 수 없게 된 것(지운 대화 · 다른 주제로 옮긴 대화)을 뺀다 */
export function prunePanes(n: PaneNode, keep: (open: string) => boolean): PaneNode | null {
  return paneLeaves(n).reduce<PaneNode | null>((acc, o) => (acc && !keep(o) ? closePane(acc, o) : acc), n)
}

export function paneMinSize(n: PaneNode, min: PaneSize = PANE_MIN): PaneSize {
  if (isLeaf(n)) return min
  const all = n.panes.map((p) => paneMinSize(p, min))
  const lines = LINE * (all.length - 1)
  const sum = (k: 'w' | 'h') => all.reduce((a, s) => a + s[k], 0) + lines
  const max = (k: 'w' | 'h') => Math.max(...all.map((s) => s[k]))
  return n.split === 'row' ? { w: sum('w'), h: max('h') } : { w: max('w'), h: sum('h') }
}

/** 비율대로 나누되 저마다 가장 작은 크기는 지킨다. 자리가 모자라면 가장 작은 크기 그대로다 */
export function fitPanes(total: number, sizes: number[], mins: number[]): number[] {
  const out = [...mins]
  const left = total - mins.reduce((a, b) => a + b, 0)
  if (left <= 0) return out
  const sum = sizes.reduce((a, b) => a + b, 0) || 1
  const want = sizes.map((s) => (s / sum) * total)
  const lack = want.map((w, i) => Math.max(0, w - mins[i]!))
  const need = lack.reduce((a, b) => a + b, 0)
  lack.forEach((l, i) => (out[i]! += need ? (l / need) * left : left / sizes.length))
  return out
}

export function placePanes(n: PaneNode, box: PaneRect, min: PaneSize = PANE_MIN): { panes: Map<string, PaneRect>; edges: PaneEdge[] } {
  const panes = new Map<string, PaneRect>()
  const edges: PaneEdge[] = []
  const walk = (node: PaneNode, r: PaneRect, path: number[]) => {
    if (isLeaf(node)) return void panes.set(node.open, r)
    const row = node.split === 'row'
    const mins = node.panes.map((p) => paneMinSize(p, min)[row ? 'w' : 'h'])
    const px = fitPanes((row ? r.w : r.h) - LINE * (node.panes.length - 1), node.sizes, mins)
    let at = row ? r.x : r.y
    node.panes.forEach((p, i) => {
      walk(p, row ? { ...r, x: at, w: px[i]! } : { ...r, y: at, h: px[i]! }, [...path, i])
      at += px[i]!
      if (i === node.panes.length - 1) return
      edges.push({ path, at: i, split: node.split, rect: row ? { x: at, y: r.y, w: LINE, h: r.h } : { x: r.x, y: at, w: r.w, h: LINE } })
      at += LINE
    })
  }
  walk(n, box, [])
  return { panes, edges }
}

/** 경계를 `delta` px 옮긴다. 양쪽 다 가장 작은 크기 아래로는 줄지 않는다 */
export function resizePanes(n: PaneNode, edge: Pick<PaneEdge, 'path' | 'at'>, delta: number, box: PaneSize, min: PaneSize = PANE_MIN): PaneNode {
  const walk = (node: PaneNode, size: PaneSize, path: number[]): PaneNode => {
    if (isLeaf(node)) return node
    const row = node.split === 'row'
    const mins = node.panes.map((p) => paneMinSize(p, min)[row ? 'w' : 'h'])
    const px = fitPanes((row ? size.w : size.h) - LINE * (node.panes.length - 1), node.sizes, mins)
    const [next, ...rest] = path
    if (next !== undefined) {
      const child = row ? { w: px[next]!, h: size.h } : { w: size.w, h: px[next]! }
      return { ...node, panes: node.panes.map((p, i) => (i === next ? walk(p, child, rest) : p)) }
    }
    const [a, b] = [edge.at, edge.at + 1]
    const move = Math.max(mins[a]! - px[a]!, Math.min(px[b]! - mins[b]!, delta))
    px[a]! += move
    px[b]! -= move
    const sum = px.reduce((x, y) => x + y, 0) || 1
    return { ...node, sizes: px.map((p) => p / sum) }
  }
  return walk(n, box, edge.path)
}

/** 저장해 둔 배치 읽기. 모양이 다르면 null */
export function parsePanes(v: unknown): PaneNode | null {
  const seen = new Set<string>()
  const read = (x: unknown): PaneNode | null => {
    if (!x || typeof x !== 'object') return null
    const o = x as Partial<PaneBranch & PaneLeaf>
    if (typeof o.open === 'string') return o.open && !seen.has(o.open) ? (seen.add(o.open), paneLeaf(o.open)) : null
    if ((o.split !== 'row' && o.split !== 'col') || !Array.isArray(o.panes) || !Array.isArray(o.sizes) || o.sizes.length !== o.panes.length) return null
    const kids = o.panes.map(read)
    if (!kids.length || kids.some((k) => !k) || o.sizes.some((s) => typeof s !== 'number' || !(s > 0))) return null
    return branch(o.split, kids as PaneNode[], o.sizes)
  }
  return read(v)
}

/** 끌어 놓을 자리: 가장자리면 그쪽에 끼우고, 가운데면 자리를 바꾼다 */
export function dropZone(x: number, y: number, size: PaneSize): PaneSide | 'center' {
  const [l, t] = [x / size.w, y / size.h]
  const near = [
    ['left', l],
    ['right', 1 - l],
    ['top', t],
    ['bottom', 1 - t],
  ] as const
  const [side, d] = near.reduce((a, b) => (b[1] < a[1] ? b : a))
  return d < 0.25 ? side : 'center'
}

/** 둘로 나눌 방향: 옆으로 나눌 폭이 되면 옆, 아니면 아래 */
export const roomySide = (r: PaneSize | undefined, min: PaneSize = PANE_MIN): 'right' | 'bottom' => (r && r.w < min.w * 2 + LINE && r.h >= min.h * 2 + LINE ? 'bottom' : 'right')
