// @vitest-environment jsdom
// 상대 경로의 파일을 찾아 링크가 생겨도 글을 새로 그리지 않는다: 새로 그리면 읽던 자리가 사라져 스크롤이 튄다
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { Markdown } from '../src/components/markdown'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root
let host: HTMLElement
beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
})

const TEXT = 'First paragraph with `code`.\n\n> quoted\n\nSee src/a.ts and [the config](conf/b.yml) or /w/c.pdf.\n\n| h |\n| - |\n| cell |\n\n```\nblock\n```'
const show = (p: Partial<React.ComponentProps<typeof Markdown>>) => act(async () => root.render(React.createElement(Markdown, { fileTitle: (x: string) => `Open ${x}`, onFile: () => {}, ...p, children: TEXT })))
const links = () => [...host.querySelectorAll('[data-file-link]')].map((a) => a.getAttribute('data-file-link'))

it('파일을 찾은 뒤에도 문단 · 인용 · 표 · 코드 칸 · 있던 링크는 같은 요소다', async () => {
  await show({ findFile: () => undefined })
  expect(links()).toEqual(['/w/c.pdf'])
  const kept = [...host.querySelectorAll('p, blockquote, table, td, pre, code, a')]
  expect(kept.length).toBeGreaterThan(7)

  await show({ findFile: (p) => `/w/${p}` })
  expect(links()).toEqual(['/w/src/a.ts', '/w/conf/b.yml', '/w/c.pdf'])
  const now = new Set(host.querySelectorAll('p, blockquote, table, td, pre, code'))
  for (const el of kept.filter((e) => e.tagName !== 'A')) expect(now.has(el), el.outerHTML).toBe(true)
})

it('요소를 그대로 두어도 누르면 마지막에 준 함수를 부르고, 도움말도 새 것이다', async () => {
  const [old, now] = [vi.fn(), vi.fn()]
  await show({ onFile: old })
  const link = host.querySelector<HTMLAnchorElement>('[data-file-link]')!
  await show({ onFile: now, fileTitle: (x) => `열기 ${x}` })
  expect(host.querySelector('[data-file-link]')).toBe(link)
  expect(link.title).toBe('열기 /w/c.pdf')
  link.click()
  expect(old).not.toHaveBeenCalled()
  expect(now).toHaveBeenCalledWith({ path: '/w/c.pdf' })
})
