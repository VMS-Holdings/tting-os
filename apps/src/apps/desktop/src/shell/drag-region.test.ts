// @vitest-environment jsdom
import { TooltipProvider } from '@tting-task-manager/ui'
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { Heading } from './Heading'
import { QuickPanel } from './QuickPanel'
import { NavFrame } from './Sidebar'

// jsdom 에 없는 것: 화면 코드가 불러올 때 바로 쓴다 (shell/theme.ts)
vi.hoisted(() => {
  window.matchMedia ??= ((query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia
})

// macOS 는 CSS `-webkit-app-region` 을 따르지 않아, 창 끌기는 Tauri 가 넣는 스크립트가 mousedown 에서 정한다.
// 아래는 그 규칙(tauri 2.13.1 `src/window/scripts/drag.js` 의 isDragRegion)을 옮긴 것: 값 없는 `data-tauri-drag-region` 은
// 눌린 요소 자신에 있을 때만 끌고, 단추 · 입력 같은 누르는 요소는 끌기를 막는다.
const ATTR = 'data-tauri-drag-region'
const CLICKABLE_TAGS = new Set(['A', 'BUTTON', 'INPUT', 'SELECT', 'TEXTAREA', 'LABEL', 'SUMMARY'])
const INTERACTIVE_ROLES = new Set(['button', 'link', 'menuitem', 'tab', 'checkbox', 'radio', 'switch', 'option'])
const clickable = (el: HTMLElement) =>
  CLICKABLE_TAGS.has(el.tagName) ||
  (el.hasAttribute('contenteditable') && el.getAttribute('contenteditable') !== 'false') ||
  (el.hasAttribute('tabindex') && el.getAttribute('tabindex') !== '-1') ||
  INTERACTIVE_ROLES.has(el.getAttribute('role') ?? '')
function isDragRegion(path: EventTarget[]): boolean {
  for (const el of path) {
    if (!(el instanceof HTMLElement)) continue
    const attr = el.getAttribute(ATTR)
    if (clickable(el) && attr === null) return false
    if (attr === null) continue
    if (attr === 'false') return false
    if (attr === 'deep') return true
    if (attr === '' || attr === 'true') return el === path[0]
  }
  return false
}

/** 이 요소를 누르면 창이 끌리는가 (mousedown 의 composedPath = 눌린 요소에서 위로) */
function drags(el: Element | null | undefined): boolean {
  if (!el) throw new Error('no element')
  const path: EventTarget[] = []
  for (let at: Element | null = el; at; at = at.parentElement) path.push(at)
  return isDragRegion([...path, document, window])
}

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root | null = null
let host: HTMLElement | null = null
async function show(node: React.ReactNode): Promise<HTMLElement> {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  await act(async () => root!.render(React.createElement(TooltipProvider, null, node)))
  return host
}
afterEach(async () => {
  await act(async () => root?.unmount())
  host?.remove()
  root = host = null
})

describe('창 끌기 자리 (#169)', () => {
  it('heading 의 빈자리는 창을 끌고, 그 안의 단추 · 탭은 그대로 눌린다', async () => {
    const el = await show(React.createElement(Heading, { route: { screen: 'tasks' } }, React.createElement('button', { type: 'button', 'data-testid': 'status' }, 'x')))
    const header = el.querySelector('header')
    expect(drags(header)).toBe(true)
    expect(drags(header?.querySelector(':scope > div.flex-1'))).toBe(true)
    expect(drags(el.querySelector('[data-testid=nav-back]'))).toBe(false)
    expect(drags(el.querySelector('[data-testid=nav-back] svg'))).toBe(false)
    expect(el.querySelectorAll('[role=radio]').length).toBeGreaterThan(0)
    for (const tab of el.querySelectorAll('[role=radio]')) expect(drags(tab)).toBe(false)
    expect(drags(el.querySelector('[data-testid=status]'))).toBe(false)
  })

  it('side navigation 맨 위 빈자리(macOS 창 단추 자리)는 창을 끈다', async () => {
    for (const windowButtons of [true, false]) {
      const el = await show(React.createElement(NavFrame, { label: 'nav', windowButtons }, React.createElement('button', { type: 'button' }, 'x')))
      expect(drags(el.querySelector('nav > div'))).toBe(true)
      expect(drags(el.querySelector('nav > button'))).toBe(false)
      await act(async () => root?.unmount())
    }
  })

  it('빠른 대화 창은 제목 줄로 끌고, 닫기 단추와 입력칸은 그대로다', async () => {
    const el = await show(React.createElement(QuickPanel))
    const bar = el.querySelector('[data-testid=quick-panel] > div')
    expect(drags(bar)).toBe(true)
    expect(drags(bar?.querySelector('h1'))).toBe(true)
    expect(bar?.querySelectorAll('button').length).toBeGreaterThan(0)
    for (const b of bar?.querySelectorAll('button') ?? []) expect(drags(b)).toBe(false)
    expect(drags(el.querySelector('[contenteditable=true]'))).toBe(false)
  })
})
