// 할 일 대화를 숨긴 할 일들. 칸 크기처럼 이 컴퓨터에 기억한다. 숨기지 않은 것이 처음 모양이다.
import * as React from 'react'

const KEY = 'tting-task-manager.task-chat-hidden'
/** 지운 할 일이 끝없이 쌓이지 않게 요즘 숨긴 것만 남긴다 */
export const HIDDEN_MAX = 500

export function parseHidden(raw: string | null): string[] {
  try {
    const v = JSON.parse(raw ?? '[]') as unknown
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []
  } catch {
    return []
  }
}

export function withHidden(list: readonly string[], task: string, on: boolean): string[] {
  const rest = list.filter((x) => x !== task)
  return on ? [...rest, task].slice(-HIDDEN_MAX) : rest
}

let list: readonly string[] | null = null
const subs = new Set<() => void>()
const read = (): readonly string[] => {
  if (list) return list
  try {
    list = parseHidden(localStorage.getItem(KEY))
  } catch {
    list = []
  }
  return list
}

export function hideChat(task: string, on: boolean): void {
  if (read().includes(task) === on) return
  list = withHidden(read(), task, on)
  try {
    localStorage.setItem(KEY, JSON.stringify(list))
  } catch {
    /* 저장 못 해도 이번 실행에는 기억한다 */
  }
  subs.forEach((f) => f())
}

export const useChatHidden = (task: string | undefined): boolean =>
  React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => void subs.delete(f)
    },
    () => !!task && read().includes(task),
  )

/** 숨긴 대화가 알릴 것: 내 답을 기다리는 승인이 먼저고, 쓰는 중이면 아직 새 답이 아니다 */
export function chatNews(c: { approvals: number; busy: boolean; unread: boolean }): 'approval' | 'working' | 'answered' | null {
  return c.approvals ? 'approval' : c.busy ? 'working' : c.unread ? 'answered' : null
}
