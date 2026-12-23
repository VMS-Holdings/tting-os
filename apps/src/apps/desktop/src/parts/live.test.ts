// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { LiveTask } from '../api-types'
import { t } from '../i18n'
import { SidebarItem, SidebarRail, TooltipProvider } from '@tting-task-manager/ui'
import { liveKinds, markSeeing, seeingSessions, sideLive, withoutOpen } from './live'
import { urgent } from './live-order'
import { LiveBadge, TaskRow } from './task'

// jsdom 에 없는 것: 화면 코드가 불러올 때 바로 쓴다 (shell/theme.ts)
vi.hoisted(() => {
  window.matchMedia ??= ((query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia
})

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root | null = null
let host: HTMLElement | null = null
async function show(node: React.ReactNode): Promise<HTMLElement> {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  await act(async () => root!.render(node))
  return host
}
afterEach(async () => {
  await act(async () => root?.unmount())
  host?.remove()
  root = host = null
})

const row = (ref: string, kind: LiveTask['kind']): LiveTask => ({ ref, title: null, project: null, kind, review: false, working: kind === 'working', at: '', since: null, model: null, run: null, session: null, approval: null })

describe('할 일 대화의 안 읽은 답 (#172)', () => {
  it('「답 옴」은 다른 표시와 같은 배지로, 내가 볼 것이라 강조해서 보인다', async () => {
    const el = await show(React.createElement('div', null, React.createElement(LiveBadge, { kind: 'answered' }), React.createElement(LiveBadge, { kind: 'working' })))
    const [answered, working] = [el.querySelector('[data-live="answered"]'), el.querySelector('[data-live="working"]')]
    expect(answered?.textContent).toBe(t('tasks.live_answered'))
    expect(answered?.className).toContain('accent')
    expect(working?.className).not.toContain('accent')
  })

  it('방 목록의 할 일 줄(둘째 줄)에 붙는다', async () => {
    const el = await show(React.createElement(TaskRow, { size: 'sm', item: { ref: '#T1004', title: 'Retention', status: 'todo' }, live: 'answered' }))
    expect(el.querySelector('[data-live="answered"]')?.textContent).toBe(t('tasks.live_answered'))
  })

  it('지금 열어 둔 방에는 달지 않는다: 보고 있는 답은 읽은 것이다', () => {
    const live = liveKinds([row('#T1', 'answered'), row('#T2', 'answered'), row('#T3', 'approval')])
    expect([...withoutOpen(live, ['#T1'])]).toEqual([
      ['#T2', 'answered'],
      ['#T3', 'approval'],
    ])
    // 내 답을 기다리는 표시는 방을 열어도 그대로다
    expect(withoutOpen(live, ['#T3'])).toBe(live)
    expect(withoutOpen(live, [undefined])).toBe(live)
  })
  it('접은 묶음은 가장 급한 상태와 그 개수를 보인다', () => {
    expect(urgent(['working', 'answered', undefined, 'answered'])).toEqual({ kind: 'answered', n: 2 })
    expect(urgent(['answered', 'interrupted', 'approval'])).toEqual({ kind: 'approval', n: 1 })
    expect(urgent([undefined])).toBeNull()
  })
})

const chatRow = (session: string, kind: LiveTask['kind']): LiveTask => ({ ...row('', kind), ref: null, session })

describe('side navigation 의 안 끝난 것 (#363)', () => {
  it('목록에서 표시가 붙은 줄을 센다: 할 일에 이어진 줄은 「할 일」, 나머지는 「일반 대화」', () => {
    const items = [row('#T1', 'working'), row('#T2', 'approval'), { ...row('#T3', 'answered'), session: 'S3' }, chatRow('S8', 'working'), chatRow('S9', 'answered')]
    expect(sideLive(items)).toEqual({ tasks: { n: 3, mine: true, working: true }, chats: { n: 2, mine: true, working: true } })
    expect(sideLive(undefined)).toEqual({ tasks: { n: 0, mine: false, working: false }, chats: { n: 0, mine: false, working: false } })
  })

  it('도는 것뿐이면 내 차례가 아니고, 기다리는 것뿐이면 도는 표시가 없다', () => {
    expect(sideLive([row('#T1', 'working'), chatRow('S9', 'interrupted')])).toEqual({ tasks: { n: 1, mine: false, working: true }, chats: { n: 1, mine: true, working: false } })
    for (const kind of ['answered', 'interrupted', 'result', 'question', 'approval'] as const) expect(sideLive([row('#T1', kind)]).tasks).toEqual({ n: 1, mine: true, working: false })
  })

  it('지금 보고 있는 대화의 「답 옴」은 세지 않는다. 내 답을 기다리는 것은 보고 있어도 센다', () => {
    const items = [{ ...row('#T3', 'answered'), session: 'S3' }, chatRow('S9', 'answered'), chatRow('S7', 'approval')]
    expect(sideLive(items, new Set(['S3', 'S9', 'S7']))).toEqual({ tasks: { n: 0, mine: false, working: false }, chats: { n: 1, mine: true, working: false } })
  })

  it('더 급한 표시에 가려진 Run 이 돌고 있어도 도는 표시가 붙는다', () => {
    expect(sideLive([{ ...row('#T1', 'approval'), working: true }]).tasks).toEqual({ n: 1, mine: true, working: true })
    // 보고 있는 방의 답 밑에서 Run 이 돌면 그 줄은 도는 것으로 남는다
    expect(sideLive([{ ...row('#T1', 'answered'), session: 'S1', working: true }], new Set(['S1'])).tasks).toEqual({ n: 1, mine: false, working: true })
  })

  it('같은 대화를 두 칸에서 보다가 한 칸을 닫아도 보고 있는 것이다', () => {
    const a = markSeeing('S1')
    const b = markSeeing('S1')
    a()
    expect(seeingSessions().has('S1')).toBe(true)
    expect(sideLive([chatRow('S1', 'answered')], seeingSessions()).chats.n).toBe(0)
    b()
    expect(seeingSessions().has('S1')).toBe(false)
    expect(sideLive([chatRow('S1', 'answered')], seeingSessions()).chats.n).toBe(1)
  })

  it('줄에는 수와 도는 표시가 붙고, 도는 것뿐이면 수를 옅게 적는다', async () => {
    const el = await show(
      React.createElement(
        'div',
        null,
        React.createElement(SidebarItem, { count: 4, busy: 'Working', 'data-testid': 'a' } as never, 'Task'),
        React.createElement(SidebarItem, { count: 2, quiet: true, busy: 'Working', 'data-testid': 'b' } as never, 'Free chats'),
        React.createElement(SidebarItem, { count: 120, 'data-testid': 'c' } as never, 'Note'),
      ),
    )
    const of = (id: string, part: string) => el.querySelector(`[data-testid="${id}"] ${part}`)
    expect(of('a', '[data-count]')?.textContent).toBe('4')
    expect(of('a', '[data-count]')?.getAttribute('data-count')).toBe('mine')
    expect(of('a', '[role="status"]')?.getAttribute('aria-label')).toBe('Working')
    expect(of('b', '[data-count]')?.getAttribute('data-count')).toBe('quiet')
    expect(of('c', '[data-count]')?.textContent).toBe('99+')
    expect(of('c', '[role="status"]')).toBeNull()
  })

  it('접으면 점만 남는다: 내 차례는 강조 색, 도는 것뿐이면 옅은 점이 깜빡인다', async () => {
    const el = await show(
      React.createElement(
        TooltipProvider,
        null,
        React.createElement(
          SidebarRail.Provider,
          { value: true },
          React.createElement(SidebarItem, { count: 4, 'data-testid': 'a' } as never, 'Task'),
          React.createElement(SidebarItem, { count: 1, quiet: true, busy: 'Working', 'data-testid': 'b' } as never, 'Free chats'),
          React.createElement(SidebarItem, { 'data-testid': 'c' } as never, 'People'),
        ),
      ),
    )
    const dots = (id: string) => [...el.querySelector(`[data-testid="${id}"]`)!.querySelectorAll('span.rounded-full')].map((d) => d.className)
    expect(dots('a').join(' ')).toContain('bg-accent')
    expect(dots('a').join(' ')).not.toContain('animate-ping')
    expect(dots('b').join(' ')).toContain('bg-ink3')
    expect(dots('b').join(' ')).toContain('animate-ping')
    expect(dots('c')).toEqual([])
    expect(el.querySelector('[data-count]')).toBeNull()
  })
})
