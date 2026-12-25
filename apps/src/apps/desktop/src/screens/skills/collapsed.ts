// 접어 둔 층 · 묶음. 앱을 켜 둔 동안(세션)만 기억한다
import * as React from 'react'
import { BUILTIN_ROLES } from '../../parts/roles'
import { OWN_GROUPS } from './model'

const KEY = 'skills.closed'
/** 처음에는 첫 역할만 펴 있고 앱 지침과 CLI 에서 가져온 것은 접혀 있다 */
const AT_FIRST = ['layer:own', 'layer:cli', ...OWN_GROUPS.map((g) => `own:${g}`), ...BUILTIN_ROLES.slice(1).map((r) => `roles:${r}`)]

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
