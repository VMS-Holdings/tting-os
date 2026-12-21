// 접어 둔 층 · 묶음. 앱을 켜 둔 동안(세션)만 기억한다
import * as React from 'react'
import { OWN_GROUPS } from './model'

const KEY = 'skills.closed'
/** 처음에는 CLI 에서 가져온 것과, 역할을 뺀 tting-task-manager 스킬 묶음이 접혀 있다 */
const AT_FIRST = ['layer:cli', ...OWN_GROUPS.filter((g) => g !== 'roles').map((g) => `own:${g}`)]

export interface Folding {
  closed: ReadonlySet<string>
  toggle: (id: string) => void
}

function read(key: string, atFirst: readonly string[]): Set<string> {
  try {
    return new Set(JSON.parse(sessionStorage.getItem(key) ?? 'null') as string[] | null ?? atFirst)
  } catch {
    return new Set(atFirst)
  }
}

export function useFolding(key = KEY, atFirst: readonly string[] = AT_FIRST): Folding {
  const [closed, setClosed] = React.useState(() => read(key, atFirst))
  const toggle = (id: string) => {
    const next = new Set(closed)
    if (!next.delete(id)) next.add(id)
    setClosed(next)
    try {
      sessionStorage.setItem(key, JSON.stringify([...next]))
    } catch {
      // 저장소를 못 쓰면 이번 화면에서만 접힌다
    }
  }
  return { closed, toggle }
}
