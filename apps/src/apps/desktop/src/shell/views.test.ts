import { describe, expect, it, vi } from 'vitest'
import { peekRoute, type ScreenId } from './nav'
import { forgetChat, goPlace, goView, PLACES, remember, SIDE_EXPLORER, SIDE_EXTENSIONS, sideRoute, viewOf, VIEWS, viewsOn } from './views'

const stubWindow = () => vi.stubGlobal('window', { location: { hash: '' }, history: { state: null, replaceState: () => {} } })

describe('heading 탭', () => {
  it('탭은 할 일 · 대화 · Explorer 셋이고 오늘은 탭이 아니다', () => {
    expect(VIEWS.map((v) => v.id)).toEqual(['tasks', 'chatting', 'explorer'])
  })
  it('숫자 키 1–4 는 오늘 · 할 일 · 대화 · Explorer 그대로다', () => {
    expect(PLACES.map((p) => [p.id, p.key])).toEqual([
      ['today', '1'],
      ['tasks', '2'],
      ['chatting', '3'],
      ['explorer', '4'],
    ])
  })
  it('탭은 자기 화면에서만 골라진다', () => {
    expect(viewOf('tasks')).toBe('tasks')
    expect(viewOf('rooms')).toBe('chatting')
    expect(viewOf('explorer')).toBe('explorer')
  })
  it('탭은 할 일의 세 화면에서만 보이고 다른 메뉴에는 없다', () => {
    for (const s of ['tasks', 'rooms', 'explorer'] as const) expect(viewsOn(s).map((v) => v.id), s).toEqual(['tasks', 'chatting', 'explorer'])
    const none: ScreenId[] = ['today', 'chats', 'note', 'mail', 'people', 'trigger', 'graph', 'plugins', 'market', 'plugin', 'settings', 'help']
    for (const s of none) expect([viewOf(s), viewsOn(s)], s).toEqual([null, []])
  })
  it('사이드바 묶음: Explorer 는 할 일부터 그래프까지(일반 대화는 할 일 바로 아래), Extensions 는 플러그인', () => {
    expect(SIDE_EXPLORER).toEqual(['tasks', 'chats', 'note', 'mail', 'people', 'trigger', 'graph'])
    expect(SIDE_EXTENSIONS).toEqual(['plugins'])
  })
  it('사이드바의 일반 대화는 고른 대화를 다시 열고, 그 대화가 할 일 방으로 옮겨 갔으면 목록을 연다', () => {
    expect(sideRoute('chats')).toEqual({ screen: 'chats' })
    remember({ screen: 'chats', session: 'S1' })
    remember({ screen: 'note' })
    expect(sideRoute('chats')).toEqual({ screen: 'chats', session: 'S1' })
    expect(sideRoute('note')).toEqual({ screen: 'note' })
    forgetChat()
    expect(sideRoute('chats')).toEqual({ screen: 'chats' })
  })
  it('고른 일반 대화는 다시 켜도 기억한다: 저장소에 남기고, 잊으면 지운다', () => {
    const store = new Map<string, string>()
    vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v), removeItem: (k: string) => void store.delete(k) })
    remember({ screen: 'chats', session: 'S7' })
    expect(store.get('tting-task-manager.last-chat')).toBe('S7')
    remember({ screen: 'chats', session: 'S7' })
    expect([...store.entries()]).toEqual([['tting-task-manager.last-chat', 'S7']])
    remember({ screen: 'chats' })
    expect(store.has('tting-task-manager.last-chat')).toBe(false)
    remember({ screen: 'chats', session: 'S8' })
    forgetChat()
    expect(store.has('tting-task-manager.last-chat')).toBe(false)
    vi.unstubAllGlobals()
  })
  it('Explorer 탭은 늘 폴더 화면을 연다: 다른 화면에서는 보던 폴더, 폴더 화면에서는 맨 위', () => {
    stubWindow()
    goView('explorer', 'note')
    expect(peekRoute()).toEqual({ screen: 'explorer' })
    remember({ screen: 'explorer', key: 'F1' })
    remember({ screen: 'note' })
    remember({ screen: 'mail' })
    goView('explorer', 'mail')
    expect(peekRoute()).toEqual({ screen: 'explorer', key: 'F1' })
    goView('explorer', 'explorer')
    expect(peekRoute()).toEqual({ screen: 'explorer' })
    vi.unstubAllGlobals()
  })
  it('숫자 키 자리로 가기: 오늘은 오늘 화면, 대화는 고른 방', () => {
    stubWindow()
    remember({ screen: 'rooms', task: '#T1' })
    goPlace('chatting', 'today')
    expect(peekRoute()).toEqual({ screen: 'rooms', task: '#T1' })
    goPlace('today', 'rooms')
    expect(peekRoute()).toEqual({ screen: 'today' })
    goPlace('tasks', 'today')
    expect(peekRoute()).toEqual({ screen: 'tasks' })
    vi.unstubAllGlobals()
  })
})
