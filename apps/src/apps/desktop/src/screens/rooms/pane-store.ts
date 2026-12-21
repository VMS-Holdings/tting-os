// 칸 배치를 화면이 바뀌어도 들고 있다가, 바뀌면 조금 모아 서버에 적는다 (주제 · 할 일 방)
import type { PaneNode } from '@tting-task-manager/ui'
import * as React from 'react'
import type { Method, ArgsOf } from '../../api'
import { call } from '../../api'
import { debounce } from '../../shell/debounce'

const SAVE_DELAY_MS = 400

export interface PaneStore {
  use: () => ReadonlyMap<string, PaneNode>
  put: (key: string, tree: PaneNode | null) => void
  save: (key: string) => void
}

export function paneStore<M extends Method>(method: M, argsOf: (key: string, tree: PaneNode | null) => ArgsOf<M>): PaneStore {
  let trees: ReadonlyMap<string, PaneNode> = new Map()
  const subs = new Set<() => void>()
  const savers = new Map<string, () => void>()
  const subscribe = (f: () => void) => {
    subs.add(f)
    return () => {
      subs.delete(f)
    }
  }
  return {
    use: () => React.useSyncExternalStore(subscribe, () => trees),
    put: (key, tree) => {
      const next = new Map(trees)
      if (tree) next.set(key, tree)
      else next.delete(key)
      trees = next
      subs.forEach((f) => f())
    },
    save: (key) => {
      const later = savers.get(key) ?? debounce(() => void call(method, argsOf(key, trees.get(key) ?? null)).catch((e: unknown) => console.warn('[layout]', e)), SAVE_DELAY_MS)
      savers.set(key, later)
      later()
    },
  }
}
