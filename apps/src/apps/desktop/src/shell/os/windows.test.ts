import { describe, expect, it } from 'vitest'
import { closed, fronted, kept, opened, patched, topWin, winOf } from './windows'

const area = { w: 1400, h: 800 }

describe('windows', () => {
  it('새 창은 앞 창과 어긋난 자리에, 맨 위에 열린다', () => {
    const one = opened([], 'today', area)
    const two = opened(one, 'tasks', area)
    expect(two).toHaveLength(2)
    expect(two[1]!.x).toBeGreaterThan(two[0]!.x)
    expect(topWin(two)!.id).toBe('tasks')
  })

  it('이미 열린 창을 열면 새로 만들지 않고 앞으로 가져온다', () => {
    const wins = opened(opened([], 'today', area), 'tasks', area)
    const again = opened(wins, 'today', area)
    expect(again).toHaveLength(2)
    expect(topWin(again)!.id).toBe('today')
  })

  it('최소화한 창은 맨 위 창으로 치지 않고, 앞으로 가져오면 다시 보인다', () => {
    const wins = patched(opened(opened([], 'today', area), 'tasks', area), 'tasks', { min: true })
    expect(topWin(wins)!.id).toBe('today')
    expect(topWin(fronted(wins, 'tasks'))!.id).toBe('tasks')
  })

  it('창이 하나도 없으면 맨 위 창이 없다', () => {
    expect(topWin(closed(opened([], 'today', area), 'today'))).toBeNull()
  })

  it('좁은 영역에서는 창이 영역보다 커지지 않는다', () => {
    const [w] = opened([], 'today', { w: 700, h: 500 })
    expect(w!.w).toBeLessThanOrEqual(700)
    expect(w!.h).toBeLessThanOrEqual(500)
  })

  it('일반 대화는 대화 창에, 할 일 폴더는 할 일 창에 들어가고, 그 밖의 화면은 자기 창을 갖는다', () => {
    expect(winOf('chats')).toBe('rooms')
    expect(winOf('rooms')).toBe('rooms')
    expect(winOf('explorer')).toBe('tasks')
    expect(winOf('tasks')).toBe('tasks')
    expect(winOf('disk')).toBe('disk')
  })

  it('끌어도 제목 줄은 영역 안에 남는다', () => {
    expect(kept({ x: 5000, y: 5000, w: 600, h: 400 }, area)).toEqual({ x: 1304, y: 776 })
    expect(kept({ x: -5000, y: -50, w: 600, h: 400 }, area)).toEqual({ x: -504, y: 0 })
  })
})
