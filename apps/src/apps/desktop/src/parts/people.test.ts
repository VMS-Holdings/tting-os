import { describe, expect, it, vi } from 'vitest'

vi.mock('../api', () => ({ call: vi.fn(), onServerEvent: vi.fn() }))

import type { Item } from '../api-types'
import { assigneeOf, belongsTo, findPerson, mentioned, withoutMention, type Who } from './people'

const PEOPLE: Who[] = [
  { handle: 'alex', name: 'Alex Morgan', me: true },
  { handle: 'seoyeon', name: 'Sarah Brooks', me: false },
  { handle: 'sarahk', name: 'Sarah Kim', me: false },
  { handle: 'minho', name: 'Mike Jensen', me: false },
]

const task = (meta: Item['meta'], tags: string[] = []) => ({ meta, tags }) as Item

describe('제목의 @이름', () => {
  it('명부의 한 사람만 가리키면 그 사람이다 (handle · 이름 · 이름 한 낱말)', () => {
    expect(mentioned('@minho 금요일까지', PEOPLE)?.who.handle).toBe('minho')
    expect(mentioned('견적 보내기 @Mike', PEOPLE)).toEqual({ who: PEOPLE[3], token: '@Mike' })
    expect(mentioned('@MikeJensen 확인', PEOPLE)?.who.handle).toBe('minho')
  })
  it('둘이 맞거나 명부에 없으면 권하지 않는다', () => {
    expect(mentioned('@Sarah 금요일까지', PEOPLE)).toBeNull()
    expect(mentioned('@nobody 확인', PEOPLE)).toBeNull()
    expect(mentioned('메일 a@minho.example 로 보내기', PEOPLE)).toBeNull()
    expect(mentioned('@Sarah', [])).toBeNull()
  })
  it('권한 낱말을 뺀 제목', () => {
    expect(withoutMention('@Mike 견적  보내기', '@Mike')).toBe('견적 보내기')
    expect(withoutMention('견적 보내기 @Mike', '@Mike')).toBe('견적 보내기')
  })
})

describe('할 일의 주인', () => {
  it('담당이 비면 나, 적혀 있으면 그 사람', () => {
    expect(assigneeOf(task({}))).toBeNull()
    expect(belongsTo(task({}), 'alex', 'alex')).toBe(true)
    expect(belongsTo(task({}), 'minho', 'alex')).toBe(false)
    expect(belongsTo(task({ assignee: 'minho' }), 'minho', 'alex')).toBe(true)
    expect(belongsTo(task({ assignee: 'minho' }), 'alex', 'alex')).toBe(false)
    expect(belongsTo(task({}, ['@minho']), 'minho', 'alex')).toBe(true)
  })
  it('handle 이 없으면 나를 찾는다', () => {
    expect(findPerson(PEOPLE, null)?.handle).toBe('alex')
    expect(findPerson(PEOPLE, '@seoyeon')?.name).toBe('Sarah Brooks')
    expect(findPerson(PEOPLE, 'ghost')).toBeUndefined()
  })
})
