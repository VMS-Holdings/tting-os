// 접어 둔 층 · 묶음. 앱을 켜 둔 동안(세션)만 기억한다
import * as React from 'react'
import { OWN_GROUPS } from './model'

const KEY = 'skills.closed'
/** 처음에는 CLI 에서 가져온 것과, 역할을 뺀 tting-os 스킬 묶음이 접혀 있다 */
const AT_FIRST = ['layer:cli', ...OWN_GROUPS.filter((g) => g !== 'roles').map((g) => `own:${g}`)]

export interface Folding {
  closed: ReadonlySet<string>
  toggle: (id: string) => void
}

function read(): Set<string> {
  try {
    return new Set(JSON.parse(sessionStorage.getItem(KEY) ?? 'null') as string[] | null ?? AT_FIRST)
  } catch {
    return new Set(AT_FIRST)
  }
}

export function useFolding(): Folding {
  const [closed, setClosed] = React.useState(read)
  const toggle = (id: string) => {
    const next = new Set(closed)
    if (!next.delete(id)) next.add(id)
    setClosed(next)
    try {
      sessionStorage.setItem(KEY, JSON.stringify([...next]))
    } catch {
      // 저장소를 못 쓰면 이번 화면에서만 접힌다
    }
  }
  return { closed, toggle }
}
