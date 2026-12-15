import { describe, expect, it } from 'vitest'
import { EXPLORER_SCREENS, viewOf, VIEWS } from './views'

describe('heading 탭', () => {
  it('탭은 넷이고 숫자 키 1–4 를 쓴다', () => {
    expect(VIEWS.map((v) => [v.id, v.key])).toEqual([
      ['today', '1'],
      ['tasks', '2'],
      ['chatting', '3'],
      ['explorer', '4'],
    ])
  })
  it('할 일 화면은 「할 일」 탭이고 Explorer 탭이 아니다', () => {
    expect(viewOf('tasks')).toBe('tasks')
    expect(viewOf('today')).toBe('today')
    expect(viewOf('rooms')).toBe('chatting')
  })
  it('사이드바 Explorer 화면과 그 안의 화면은 Explorer 탭이다', () => {
    for (const s of EXPLORER_SCREENS) expect(viewOf(s), s).toBe('explorer')
    expect(viewOf('market')).toBe('explorer')
    expect(viewOf('plugin')).toBe('explorer')
  })
  it('도움말 · 설정에서는 탭이 골라지지 않는다', () => {
    expect(viewOf('help')).toBeNull()
    expect(viewOf('settings')).toBeNull()
  })
})
