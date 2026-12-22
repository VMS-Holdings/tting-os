import { describe, expect, it, vi } from 'vitest'
import { back, chatRoute, forward, fromTarget, go, parseHash, peekRoute, replace, taskRoute, toHash } from './nav'

const stubWindow = () => vi.stubGlobal('window', { location: { hash: '' }, history: { state: null, replaceState: () => {} } })

describe('해시 라우팅', () => {
  it('해시 → Route', () => {
    expect(parseHash('#/today')).toEqual({ screen: 'today' })
    expect(parseHash('#/rooms?task=%23T1001&run=R4001')).toEqual({ screen: 'rooms', task: '#T1001', run: 'R4001' })
    expect(parseHash('#/chats?session=S1&seq=12')).toEqual({ screen: 'chats', session: 'S1', seq: 12 })
    expect(parseHash('#/settings?tab=tools')).toEqual({ screen: 'settings', tab: 'tools' })
    expect(parseHash('#/settings?tab=skills&doc=usage&key=claude%3Arelease-notes')).toEqual({ screen: 'settings', tab: 'skills', doc: 'usage', key: 'claude:release-notes' })
    expect(parseHash('#/desk')).toBe('desk')
    expect(parseHash('#/quick')).toBeNull()
    expect(parseHash('#/nope')).toBeNull()
    expect(parseHash('')).toBeNull()
  })
  it('Route → 해시 → Route 가 같다', () => {
    for (const r of [
      { screen: 'today' as const },
      { screen: 'rooms' as const, task: '#T1001', run: 'R4001' },
      { screen: 'note' as const, key: '@inbox', ref: '#M2003' },
      { screen: 'note' as const, key: '회의-노트/12월' },
      { screen: 'graph' as const, key: 'urn:x/y z' },
      { screen: 'chats' as const, session: 'S1', seq: 4 },
    ])
      expect(parseHash(toHash(r))).toEqual(r)
  })
  it('알림 route 문자열 · 객체', () => {
    expect(fromTarget('#/help')).toEqual({ screen: 'help' })
    expect(fromTarget({ screen: 'rooms', task: '#T1', extra: 1 })).toEqual({ screen: 'rooms', task: '#T1' })
    expect(fromTarget('#/members')).toEqual({ screen: 'people' })
    expect(parseHash('#/members')).toEqual({ screen: 'people' })
  })
  it('옛 화면 주소는 새 자리로 간다', () => {
    expect(parseHash('#/board')).toEqual({ screen: 'tasks', key: 'window.board' })
    expect(fromTarget({ screen: 'board' })).toEqual({ screen: 'tasks', key: 'window.board' })
    expect(parseHash('#/docs?doc=getting-started')).toEqual({ screen: 'help', tab: 'docs', doc: 'getting-started' })
    expect(fromTarget('#/docs')).toEqual({ screen: 'help', tab: 'docs' })
    expect(parseHash('#/skills?tab=library&key=library%3Apr-review')).toEqual({ screen: 'settings', tab: 'skills', key: 'library:pr-review' })
    expect(parseHash('#/tasks?tab=requests')).toEqual({ screen: 'tasks', tab: 'requests' })
  })
  it('할 일 없이 대화만 가리키는 옛 주소 · 알림 · 검색 결과는 일반 대화로, 할 일 방은 대화 탭으로 간다', () => {
    expect(parseHash('#/rooms?session=S1&seq=12')).toEqual({ screen: 'chats', session: 'S1', seq: 12 })
    expect(fromTarget({ screen: 'rooms', session: 'S1' })).toEqual(chatRoute('S1'))
    expect(fromTarget({ screen: 'rooms', task: null, session: 'S1', seq: 3 })).toEqual(chatRoute('S1', 3))
    expect(fromTarget({ screen: 'chats', session: 'S1', seq: 3 })).toEqual({ screen: 'chats', session: 'S1', seq: 3 })
    expect(fromTarget({ screen: 'rooms', task: '#T1', session: 'S1', seq: 3 })).toEqual({ screen: 'rooms', task: '#T1', session: 'S1', seq: 3 })
    expect(parseHash('#/rooms?task=%23T1')).toEqual(taskRoute('#T1'))
    expect(parseHash('#/rooms')).toEqual({ screen: 'rooms' })
    stubWindow()
    go({ screen: 'rooms', session: 'S9' })
    expect(peekRoute()).toEqual({ screen: 'chats', session: 'S9' })
    vi.unstubAllGlobals()
  })
  it('자리를 바꿔 치우면 뒤로 가도 그 주소로 돌아가지 않는다', () => {
    stubWindow()
    go({ screen: 'today' })
    go(chatRoute('S1'))
    replace(taskRoute('#T1'))
    expect(peekRoute()).toEqual(taskRoute('#T1'))
    back()
    expect(peekRoute()).toEqual({ screen: 'today' })
    vi.unstubAllGlobals()
  })
  it('설정에서 뺀 메뉴의 옛 주소는 옮겨 간 화면으로 간다', () => {
    expect(parseHash('#/settings?tab=plugins')).toEqual({ screen: 'plugins' })
    expect(parseHash('#/settings?tab=marketplace')).toEqual({ screen: 'market' })
    expect(parseHash('#/settings?tab=batch')).toEqual({ screen: 'trigger', tab: 'scheduler' })
    expect(fromTarget({ screen: 'settings', tab: 'batch' })).toEqual({ screen: 'trigger', tab: 'scheduler' })
    expect(parseHash('#/settings?tab=models')).toEqual({ screen: 'settings', tab: 'models' })
    vi.stubGlobal('window', { location: { hash: '' }, history: { state: null, replaceState: () => {} } })
    go({ screen: 'settings', tab: 'plugins' })
    expect(peekRoute()).toEqual({ screen: 'plugins' })
    vi.unstubAllGlobals()
  })
  it('뒤로 간 뒤 앞으로 돌아오고, 새로 이동하면 앞으로 갈 곳이 없다', () => {
    vi.stubGlobal('window', { location: { hash: '' }, history: { state: null, replaceState: () => {} } })
    const room = { screen: 'rooms' as const, task: '#T1' }
    go({ screen: 'tasks' })
    go(room)
    back()
    expect(peekRoute()).toEqual({ screen: 'tasks' })
    forward()
    expect(peekRoute()).toEqual(room)
    back()
    go({ screen: 'help' })
    forward()
    expect(peekRoute()).toEqual({ screen: 'help' })
    vi.unstubAllGlobals()
  })
})
