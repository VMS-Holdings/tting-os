import { describe, expect, it } from 'vitest'
import note from './note'

describe('Note 활동 기록 (고정 자료)', () => {
  it('페이지를 옮기고 지웠다 되살려도 기록이 따라가고, 이어 쓴 저장은 한 줄로 합친다', () => {
    const via = { _via: { plugin: 'folders', origin: 'process' as const } }
    const p = note['note.create']({ vault: 'test', title: 'Plan', ...via })
    note['note.save']({ vault: 'test', path: p.path, body: 'a' })
    note['note.save']({ vault: 'test', path: p.path, title: 'Plan 2' })
    note['note.create']({ vault: 'test', title: 'Archive' })
    const moved = note['note.move']({ vault: 'test', path: p.path, parent: 'archive' }).path
    note['note.delete']({ vault: 'test', path: moved })
    const id = note['note.trash']({ vault: 'test' }).items[0]!.id
    const back = note['note.restore']({ vault: 'test', id }).path
    const log = note['note.activity']({ vault: 'test', path: back }).items
    expect(log.map((e) => [e.action, e.actor])).toEqual([
      ['restore', 'app'],
      ['delete', 'app'],
      ['move', 'app'],
      ['save', 'app'],
      ['create', 'plugin:folders'],
    ])
    expect(log[3]!.detail.fields).toEqual(['body', 'title'])
  })
})
