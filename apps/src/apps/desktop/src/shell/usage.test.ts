import { describe, expect, it } from 'vitest'
import { pathOf } from './usage'

describe('사용 정보의 화면 경로', () => {
  it('화면과 탭만 담는다', () => {
    expect(pathOf({ screen: 'today' })).toBe('/today')
    expect(pathOf({ screen: 'tasks' }, 'board')).toBe('/tasks/board')
    expect(pathOf({ screen: 'trigger' })).toBe('/trigger/watch')
    expect(pathOf({ screen: 'market', tab: 'search' })).toBe('/market/search')
    expect(pathOf({ screen: 'settings', tab: 'connections' })).toBe('/settings/connections')
    expect(pathOf({ screen: 'settings', tab: 'nowhere' })).toBe('/settings/appearance')
  })

  it('할 일 · 대화 · 폴더 · 노트의 id 와 이름은 담지 않는다', () => {
    expect(pathOf({ screen: 'rooms', task: '#T1001', run: 'R4002' })).toBe('/rooms')
    expect(pathOf({ screen: 'rooms', task: '#T1001', out: '01JH' })).toBe('/rooms/output')
    expect(pathOf({ screen: 'chats', session: '01JH' })).toBe('/chats')
    expect(pathOf({ screen: 'note', key: 'roadmap/q1' })).toBe('/note')
    expect(pathOf({ screen: 'explorer', key: 'F01' })).toBe('/explorer')
    expect(pathOf({ screen: 'plugin', key: 'my-plugin' })).toBe('/plugin')
    expect(pathOf({ screen: 'market', key: 'sku-1' })).toBe('/market/item')
    expect(pathOf({ screen: 'help', tab: '내 문서' })).toBe('/help')
  })
})
