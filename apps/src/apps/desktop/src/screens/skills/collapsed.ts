// 접어 둔 묶음. 앱을 켜 둔 동안(세션)만 기억한다
import * as React from 'react'

const KEY = 'skills.collapsed'

function read(): Set<string> {
  try {
    return new Set(JSON.parse(sessionStorage.getItem(KEY) ?? '[]') as string[])
  } catch {
    return new Set()
  }
}

export function useCollapsed(): [ReadonlySet<string>, (id: string) => void] {
  const [set, setSet] = React.useState(read)
  const toggle = (id: string) => {
    const next = new Set(set)
    if (!next.delete(id)) next.add(id)
    setSet(next)
    try {
      sessionStorage.setItem(KEY, JSON.stringify([...next]))
    } catch {
      // 저장소를 못 쓰면 이번 화면에서만 접힌다
    }
  }
  return [set, toggle]
}
