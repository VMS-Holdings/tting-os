// 할 일 방 오른쪽의 칸 배치: Run 목록 · Run · 결과물. 할 일마다 서버에 저장한다.
import { hasPane, paneLeaf, paneLeaves, type PaneNode, type PaneSide, parsePanes, prunePanes, replacePane, splitPane } from '@tting-task-manager/ui'
import * as React from 'react'
import { call } from '../../api'
import { paneStore } from './pane-store'

export const LIST = 'list'
/** 이 컴퓨터의 화면에만 두던 배치 */
const LOCAL = 'tting-task-manager.task-panes'

export const runPane = (id: string) => `run:${id}`
export const outPane = (id: string) => `out:${id}`
export const isRunPane = (open: string) => open.startsWith('run:')
export const isOutPane = (open: string) => open.startsWith('out:')
export const idOf = (open: string) => open.slice(open.indexOf(':') + 1)

/** Run 목록만 있는 배치는 처음 모양이라 저장하지 않는다 */
export const isFirst = (tree: PaneNode) => JSON.stringify(tree) === JSON.stringify(paneLeaf(LIST))

const store = paneStore('app.set_layout', (ref, tree) => ({ ref, layout: tree && !isFirst(tree) ? tree : null }))

export function localLayouts(raw: string | null): [task: string, layout: PaneNode][] {
  try {
    const v = JSON.parse(raw ?? '[]') as unknown
    if (!Array.isArray(v)) return []
    return v.flatMap((x) => {
      const tree = Array.isArray(x) && typeof x[0] === 'string' ? parsePanes(x[1]) : null
      return tree ? [[x[0] as string, tree] as [string, PaneNode]] : []
    })
  } catch {
    return []
  }
}

let moved: Promise<void> | null = null
/** 화면에 두던 배치를 한 번 서버로 옮긴다 */
const moveLocal = (): Promise<void> =>
  (moved ??= (async () => {
    let raw: string | null = null
    try {
      raw = localStorage.getItem(LOCAL)
      if (raw !== null) localStorage.removeItem(LOCAL)
    } catch {
      return
    }
    // 그사이 지운 할 일의 것은 넣지 못한다
    await Promise.all(localLayouts(raw).map(([ref, layout]) => call('app.set_layout', { ref, layout }).catch(() => undefined)))
  })())

/** 저장된 배치와 바꾸기. 다 읽기 전에는 `null` 이고, 그동안 바꾼 것은 저장된 것을 이긴다 */
export function useTaskPanes(task: string): [PaneNode | null, (next: PaneNode) => void] {
  const kept = store.use().get(task) ?? null
  const [failed, setFailed] = React.useState(false)
  React.useEffect(() => {
    if (kept) return
    let on = true
    const loaded = (v: unknown) => on && store.put(task, parsePanes(v) ?? paneLeaf(LIST))
    moveLocal()
      .then(() => call('app.layout', { ref: task }))
      .then((r) => loaded(r.layout))
      .catch(() => on && setFailed(true))
    return () => {
      on = false
    }
  }, [task, !kept])
  const set = React.useCallback(
    (next: PaneNode) => {
      store.put(task, next)
      store.save(task)
    },
    [task],
  )
  return [kept ?? (failed ? paneLeaf(LIST) : null), set]
}

/** 지금 그릴 배치: 없어진 Run · 결과물을 빼고, 주소가 가리키는 것이 없으면 고른 칸에서 연다 */
export function arrange(tree: PaneNode, want: string | null, selected: string | null, exists: (open: string) => boolean): PaneNode {
  const kept = prunePanes(tree, (o) => o === LIST || o === want || exists(o)) ?? paneLeaf(LIST)
  if (!want || hasPane(kept, want)) return kept
  const all = paneLeaves(kept)
  return replacePane(kept, all.includes(LIST) ? LIST : selected && all.includes(selected) ? selected : all[0]!, want)
}

export const openBeside = (tree: PaneNode, from: string, open: string, side: PaneSide): PaneNode => (hasPane(tree, open) ? tree : splitPane(tree, from, open, side))
