import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const act = vi.hoisted(() => vi.fn(async () => ({ read: 1 })))
vi.mock('./data', () => ({ act }))
const openUrl = vi.hoisted(() => vi.fn())
vi.mock('../api', () => ({ openUrl }))
vi.mock('../i18n', () => ({ t: (k: string) => k, useT: () => (k: string) => k }))

import { go, peekRoute } from './nav'
import { canOpen, openNotice } from './open-notice'

beforeEach(() => {
  vi.stubGlobal('window', { location: { hash: '' }, history: { state: null, replaceState: () => {} } })
  act.mockClear()
  go({ screen: 'today' })
})
afterEach(() => vi.unstubAllGlobals())

describe('알림 열기 (종의 줄 · 토스트 · OS 알림)', () => {
  it('그 화면으로 가고 읽음으로 돌린다', () => {
    openNotice({ id: 'N2', route: { screen: 'rooms', task: '#T1001', run: 'R4002' } })
    expect(peekRoute()).toEqual({ screen: 'rooms', task: '#T1001', run: 'R4002' })
    expect(act).toHaveBeenCalledWith('notices.read', { id: 'N2' })
  })
  it('옛 주소는 옮겨 간 화면으로, 읽은 것은 다시 부르지 않는다', () => {
    openNotice({ id: 'N4', route: { screen: 'settings', tab: 'batch' }, read: true })
    expect(peekRoute()).toEqual({ screen: 'trigger', tab: 'scheduler' })
    expect(act).not.toHaveBeenCalled()
  })
  it('tting 에서 온 알림은 기본 브라우저로 열고 보던 화면에 남는다', () => {
    const route = { url: 'https://app.tting.ai/notifications' }
    openNotice({ id: 'tting:n1', route })
    expect(openUrl).toHaveBeenCalledWith(route.url)
    expect(peekRoute()).toEqual({ screen: 'today' })
    expect(act).toHaveBeenCalledWith('notices.read', { id: 'tting:n1' })
    expect([canOpen(route), canOpen('#/mail'), canOpen(null)]).toEqual([true, true, false])
  })
  it('바탕화면 창에서 넘어온 「해결 시도하기」는 화면을 옮기기 전에 서버에 묻는다', () => {
    act.mockResolvedValueOnce(null as never)
    const failures = [{ method: 'tasks.list', at: 1, message: 'boom' }]
    openNotice({ route: { error_help: { text: 'boom', failures, desk: true } } })
    expect(act).toHaveBeenCalledWith('chat.error_help', { text: 'boom', failures })
    expect(peekRoute()).toEqual({ screen: 'today' })
  })
  it('갈 곳이 없으면 보던 화면에 남는다', () => {
    openNotice({ id: 'N9', route: null })
    expect(peekRoute()).toEqual({ screen: 'today' })
    expect(act).toHaveBeenCalledWith('notices.read', { id: 'N9' })
  })
})
