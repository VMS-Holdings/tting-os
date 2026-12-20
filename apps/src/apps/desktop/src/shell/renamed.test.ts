import { describe, expect, it } from 'vitest'
import { adoptStoredKeys } from './renamed'

function store(init: Record<string, string>) {
  const m = new Map(Object.entries(init))
  return {
    get length() {
      return m.size
    },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    all: () => Object.fromEntries(m),
  }
}

describe('앱 이름이 바뀌기 전의 화면 설정', () => {
  const old = (name: string) => `tting-os.${name}` // keep-legacy-name

  it('새 이름의 키로 옮기고 옛 키를 지운다. 다른 키는 그대로다', () => {
    const s = store({ [old('workspace')]: 'acme', [old('zoom')]: '1.1', [old('view.tasks.view')]: 'folders', 'split:tools-dock': '[70,30]' })
    adoptStoredKeys(s)
    expect(s.all()).toEqual({
      'tting-task-manager.workspace': 'acme',
      'tting-task-manager.zoom': '1.1',
      'tting-task-manager.view.tasks.view': 'folders',
      'split:tools-dock': '[70,30]',
    })
  })

  it('새 키에 이미 값이 있으면 덮지 않는다', () => {
    const s = store({ [old('workspace')]: 'acme', 'tting-task-manager.workspace': 'default' })
    adoptStoredKeys(s)
    expect(s.all()).toEqual({ 'tting-task-manager.workspace': 'default' })
    adoptStoredKeys(s)
    expect(s.all()).toEqual({ 'tting-task-manager.workspace': 'default' })
  })
})
