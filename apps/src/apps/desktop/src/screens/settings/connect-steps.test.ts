// @vitest-environment jsdom
import { TooltipProvider } from '@tting-task-manager/ui'
import * as React from 'react'
import { act as settle } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { AccountConnection } from '../../api-types'
import accounts from '../../fixtures/accounts'
import { inAllLanguages, setFrameLang, tKey } from '../../i18n'
import { ConnectDialog, waysOf } from './ConnectDialog'

// jsdom 에 없는 것: 화면 코드가 불러올 때 바로 쓴다 (shell/theme.ts)
vi.hoisted(() => {
  window.matchMedia ??= ((query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia
})
;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true

const NAVER = 'settings.connections.step.naver_app_password'
const SHARED = 'settings.connections.step.app_password'
const LANGS = ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR'] as const
type Target = 'naver.mail' | 'naver.calendar' | 'google.mail' | 'icloud.mail'
type Mode = 'new' | 'change'
// pairwise.mjs 의 조합: 서비스 × 언어 × 새 연결 · 로그인 바꾸기
const modes: Record<Target, Mode[]> = {
  'naver.mail': ['new', 'change', 'new', 'new', 'new', 'new', 'new'],
  'naver.calendar': ['change', 'new', 'change', 'change', 'change', 'change', 'change'],
  'google.mail': ['new', 'change', 'new', 'new', 'new', 'new', 'new'],
  'icloud.mail': ['new', 'change', 'new', 'new', 'new', 'new', 'new'],
}
const CASES = (Object.keys(modes) as Target[]).flatMap((target) => LANGS.map((lang, i) => ({ target, lang, mode: modes[target][i]! })))

const ways = waysOf(accounts['accounts.catalog']().items)
const wayOf = (target: Target) => ways.find((w) => `${w.provider}.${w.setup.kind}` === target)!

let root: Root
let host: HTMLElement
beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await settle(async () => root.unmount())
  host.remove()
  setFrameLang('en')
})

const steps = async (target: Target, mode: Mode) => {
  const way = wayOf(target)
  const connection = mode === 'change' ? ({ key: 'c1', name: 'Mine', note: null, username: 'alex', client_id: null, accounts: [] } as unknown as AccountConnection) : undefined
  const none = () => {}
  const dialog = React.createElement(ConnectDialog, { ways: [way], connection, onRecheck: none, onClose: none, onOutcome: none })
  await settle(async () => root.render(React.createElement(TooltipProvider, null, dialog)))
  return [...document.querySelectorAll('[role=dialog] ol > li p')].map((p) => p.textContent)
}

describe('연결 창의 앱 비밀번호 단계', () => {
  it.each(CASES)('$target · $lang · $mode', async ({ target, lang, mode }) => {
    setFrameLang(lang)
    const shown = await steps(target, mode)
    const [mine, other] = target.startsWith('naver') ? [NAVER, SHARED] : [SHARED, NAVER]
    expect(shown.at(-1)).toBe(tKey(mine))
    expect(shown).not.toContain(tKey(other))
  })

  it('네이버 문구는 언어마다 다르고, 공용 문구와도 다르며, 키가 그대로 보이지 않는다', () => {
    const naver = inAllLanguages(NAVER)
    expect(new Set([...naver, ...inAllLanguages(SHARED)]).size).toBe(LANGS.length * 2)
    expect(naver).not.toContain(NAVER)
  })

  it('언어를 바꿨다가 돌아오면 같은 문구로 돌아온다', async () => {
    const first = await steps('naver.mail', 'new')
    for (const lang of LANGS) await settle(async () => setFrameLang(lang))
    await settle(async () => setFrameLang('en'))
    expect(await steps('naver.mail', 'new')).toEqual(first)
  })
})
