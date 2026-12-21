// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { LiveTask } from '../api-types'
import { t } from '../i18n'
import { liveKinds, withoutOpen } from './live'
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

const row = (ref: string, kind: LiveTask['kind']): LiveTask => ({ ref, title: null, project: null, kind, review: false, at: '', since: null, model: null, run: null, session: null, approval: null })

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
