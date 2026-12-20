import { describe, expect, it } from 'vitest'
import type { DiskEntry } from '../../api-types'
import { appFor, childDir, freeName, picked, shown, sizeText, stepped, trail } from './model'

const entry = (name: string): DiskEntry => ({ name, kind: 'file', size: 1, modified_ms: 0, hidden: name.startsWith('.') })

describe('disk model', () => {
  it('자리를 위에서부터 한 칸씩 푼다', () => {
    expect(trail('')).toEqual([])
    expect(trail('src/billing')).toEqual([
      { name: 'src', dir: 'src' },
      { name: 'billing', dir: 'src/billing' },
    ])
  })

  it('맨 위에서는 이름만, 아래에서는 이어 붙인다', () => {
    expect(childDir('', 'src')).toBe('src')
    expect(childDir('src', 'billing')).toBe('src/billing')
  })

  it('숨긴 파일은 켰을 때만 보인다', () => {
    const items = [entry('.env'), entry('README.md')]
    expect(shown(items, false).map((i) => i.name)).toEqual(['README.md'])
    expect(shown(items, true)).toHaveLength(2)
  })

  it('크기는 1024 단위로 줄여 적는다', () => {
    expect(sizeText(640, 'en')).toBe('640 byte')
    expect(sizeText(1536, 'en')).toBe('1.5 kB')
    expect(sizeText(5 * 1024 * 1024, 'en')).toBe('5 MB')
  })

  it('새 이름은 있는 이름을 피하고 확장자를 지킨다', () => {
    expect(freeName('notes', [])).toBe('notes')
    expect(freeName('notes', ['notes', 'notes 2'])).toBe('notes 3')
    expect(freeName('a.txt', ['a.txt'])).toBe('a 2.txt')
    expect(freeName('.env', ['.env'])).toBe('.env 2')
  })

  it('누르면 하나, 보조 키로 더하거나 빼고, Shift 로 사이를 모두 고른다', () => {
    const order = ['a', 'b', 'c', 'd']
    expect([...picked(order, new Set(['a']), 'a', 'c', 'one')]).toEqual(['c'])
    expect([...picked(order, new Set(['a']), 'a', 'c', 'toggle')]).toEqual(['a', 'c'])
    expect([...picked(order, new Set(['a', 'c']), 'a', 'c', 'toggle')]).toEqual(['a'])
    expect([...picked(order, new Set(['d']), 'd', 'b', 'range')]).toEqual(['b', 'c', 'd'])
  })

  it('화살표는 칸 수만큼 옮기고 끝에서는 머문다', () => {
    const order = ['a', 'b', 'c', 'd', 'e']
    expect(stepped(order, null, 'ArrowRight', 3)).toBe('a')
    expect(stepped(order, 'a', 'ArrowRight', 3)).toBe('b')
    expect(stepped(order, 'b', 'ArrowDown', 3)).toBe('e')
    expect(stepped(order, 'd', 'ArrowDown', 3)).toBe('d')
    expect(stepped(order, 'a', 'ArrowLeft', 3)).toBe('a')
  })

  it('파일은 확장자에 맞는 기본 앱으로 열고, 모르는 것은 OS 에 맡긴다', () => {
    expect(appFor('notes.txt')).toBe('notepad')
    expect(appFor('Report.MD')).toBe('doc')
    expect(appFor('q4.slides.md')).toBe('slide')
    expect(appFor('data.csv')).toBe('sheet')
    expect(appFor('photo.png')).toBeNull()
    expect(appFor('.env')).toBeNull()
  })
})
