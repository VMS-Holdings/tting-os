// 지금 고른 workspace. 할 일 RPC 에 붙고(api.WS_METHODS), 바뀌면 그 화면들이 다시 부른다.
import * as React from 'react'
import { setRequestWorkspace } from '../api'
import type { Workspace } from '../api-types'

const KEY = 'tting-task-manager.workspace'
const stored = (): string | null => {
  try {
    return localStorage.getItem(KEY)
  } catch {
    return null
  }
}
let current: string | null = stored()
let list: Workspace[] = []
const subs = new Set<() => void>()
const emit = () => subs.forEach((f) => f())
setRequestWorkspace(current)

export function setWorkspace(name: string): void {
  if (name === current) return
  current = name
  setRequestWorkspace(name)
  try {
    localStorage.setItem(KEY, name)
  } catch {
    /* 저장 못 해도 이번 실행에는 쓴다 */
  }
  emit()
}

/** 보기 칸: 셸이 고른 workspace 를 따른다 (저장하지 않는다) */
export function followWorkspace(name: string | null): void {
  if (name === current) return
  current = name
  setRequestWorkspace(name)
  emit()
}

/** 빠른 대화 창: 앱 창에서 마지막에 고른 workspace 를 따른다 */
export const followStoredWorkspace = (): void => followWorkspace(stored() ?? current)

/** workspaces.list 결과를 받는다. 지금 고른 것이 목록에 없으면 첫 것으로 */
export function setWorkspaces(items: Workspace[]): void {
  list = items
  if (list.length && !list.some((w) => w.name === current)) {
    current = list[0]!.name
    setRequestWorkspace(current)
  }
  emit()
}

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export function useWorkspace(): string | null {
  return React.useSyncExternalStore(subscribe, () => current)
}

export function useWorkspaces(): Workspace[] {
  return React.useSyncExternalStore(subscribe, () => list)
}
