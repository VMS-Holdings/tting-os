// 할 일 방 오른쪽의 패인 배치: Run 목록 · Run · 결과물. 할 일마다 이 컴퓨터에 기억한다.
import { closePane, hasPane, paneLeaf, paneLeaves, type PaneNode, type PaneSide, parsePanes, prunePanes, replacePane, splitPane } from '@tting-task-manager/ui'
import * as React from 'react'

export const LIST = 'list'
/** 나눠 여는 칸의 한도. 넘으면 가장 오래 안 본 칸을 닫는다 (그 Run 은 다른 칸의 Run 고르기에 그대로 있다) */
export const PANES_MAX = 4
const KEPT = 50
const KEY = 'tting-task-manager.task-panes'

export const runPane = (id: string) => `run:${id}`
export const outPane = (id: string) => `out:${id}`
export const isRunPane = (open: string) => open.startsWith('run:')
export const isOutPane = (open: string) => open.startsWith('out:')
export const idOf = (open: string) => open.slice(open.indexOf(':') + 1)

type Kept = [task: string, layout: unknown][]

const read = (): Kept => {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? '[]') as unknown
    return Array.isArray(v) ? v.filter((x): x is Kept[number] => Array.isArray(x) && typeof x[0] === 'string') : []
  } catch {
    return []
  }
}

/** 최근에 바꾼 할 일이 앞이다. Run 목록만 있는 배치는 처음 모양이라 두지 않는다 */
export function keep(all: Kept, task: string, tree: PaneNode): Kept {
  const rest = all.filter(([t]) => t !== task)
  return JSON.stringify(tree) === JSON.stringify(paneLeaf(LIST)) ? rest : [[task, tree] as Kept[number], ...rest].slice(0, KEPT)
}

export function useTaskPanes(task: string): [PaneNode, (next: PaneNode) => void] {
  const [tree, setTree] = React.useState<PaneNode>(() => parsePanes(read().find(([t]) => t === task)?.[1]) ?? paneLeaf(LIST))
  const set = React.useCallback(
    (next: PaneNode) => {
      setTree(next)
      try {
        localStorage.setItem(KEY, JSON.stringify(keep(read(), task, next)))
      } catch {
        /* 저장 못 해도 보는 동안에는 그대로다 */
      }
    },
    [task],
  )
  return [tree, set]
}

/** 지금 그릴 배치: 없어진 Run · 결과물을 빼고, 주소가 가리키는 것이 없으면 고른 칸에서 연다 */
export function arrange(tree: PaneNode, want: string | null, selected: string | null, exists: (open: string) => boolean): PaneNode {
  const kept = prunePanes(tree, (o) => o === LIST || o === want || exists(o)) ?? paneLeaf(LIST)
  if (!want || hasPane(kept, want)) return kept
  const all = paneLeaves(kept)
  return replacePane(kept, all.includes(LIST) ? LIST : selected && all.includes(selected) ? selected : all[0]!, want)
}

/** 옆에 연다. 한도를 넘으면 `seen`(최근에 본 순)에서 가장 뒤의 것을 닫는다 */
export function openBeside(tree: PaneNode, from: string, open: string, side: PaneSide, seen: readonly string[]): PaneNode {
  if (hasPane(tree, open)) return tree
  const all = paneLeaves(tree)
  let base = tree
  if (all.length >= PANES_MAX) {
    const rank = (o: string) => (seen.includes(o) ? seen.indexOf(o) : seen.length)
    const oldest = all.filter((o) => o !== from).sort((a, b) => rank(b) - rank(a))[0]
    base = (oldest && closePane(tree, oldest)) || tree
  }
  return splitPane(base, from, open, side)
}
