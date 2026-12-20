// @vitest-environment jsdom
import { TooltipProvider } from '@tting-task-manager/ui'
import * as React from 'react'
import { act as settle } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { t } from '../../i18n'
import { AccountPage } from './TtingPages'
import { ConnectionsPage } from './ConnectionsPage'

// jsdom 에 없는 것: 화면 코드가 불러올 때 바로 쓴다 (shell/theme.ts)
vi.hoisted(() => {
  window.matchMedia ??= ((query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} })) as unknown as typeof window.matchMedia
})

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root
let host: HTMLElement
const show = (page: React.FC) => settle(async () => root.render(React.createElement(TooltipProvider, null, React.createElement(page))))
/** 고정 자료가 답할 때까지 기다린다 */
async function until<R>(look: () => R | null | undefined | false): Promise<R> {
  for (let i = 0; i < 200; i++) {
    const got = look()
    if (got) return got
    await settle(async () => void (await new Promise((r) => setTimeout(r, 25))))
  }
  throw new Error(`not shown: ${look}\n${host.textContent}`)
}
const press = (b: Element | null | undefined) => settle(async () => (b as HTMLElement).click())
const names = (row: Element) => [...row.querySelectorAll('button')].map((b) => b.textContent)
const status = (row: Element) => row.querySelector('[role=status]')?.getAttribute('aria-label') ?? null
const WAITING = [t('settings.connections.login_reopen'), t('common.cancel')]
// 화면 전체를 고정 자료로 띄운다. 느린 기계에서도 기본 5초에 걸리지 않게 넉넉히 둔다
vi.setConfig({ testTimeout: 20_000 })

beforeEach(() => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await settle(async () => root.unmount())
  host.remove()
})

describe('브라우저 로그인을 기다리는 줄 (#187)', () => {
  it('설정 → 연결: 기다리는 서비스 줄은 「계정 추가」 대신 상태와 「브라우저 다시 열기」 · 「취소」를 보이고, 취소하면 돌아온다', async () => {
    await show(ConnectionsPage)
    const service = (id: string) => host.querySelector(`[data-service="${id}"]`)
    // 서비스 줄(catalog)이 기다리는 로그인(list)보다 먼저 그려진다
    const trello = await until(() => (status(service('trello') ?? host) === t('settings.connections.login_waiting') ? service('trello') : null))
    expect(names(trello)).toEqual(WAITING)
    // 기다리는 것이 없는 줄은 그대로다
    for (const id of ['notion', 'linear', 'custom']) {
      expect(status(service(id)!), id).toBeNull()
      expect(names(service(id)!), id).toHaveLength(1)
    }

    await press(trello.querySelectorAll('button')[1])
    await until(() => status(service('trello')!) === null)
    expect(names(service('trello')!)).toEqual([t('settings.connections.add_account')])
  })

  it('설정 → 연결: 「다시 연결」을 누른 연결 줄이 기다리는 상태가 되고, 취소하면 「다시 연결」로 돌아온다', async () => {
    await show(ConnectionsPage)
    const linear = () => host.querySelector('[data-connection="linear_browser"]')
    const button = (name: string) => [...(linear()?.querySelectorAll('button') ?? [])].find((b) => b.textContent === name)
    await press(await until(() => button(t('settings.connections.reconnect'))))
    await until(() => status(linear()!) === t('settings.connections.login_waiting'))
    expect(button(t('settings.connections.reconnect'))).toBeUndefined()
    expect(button(t('settings.connections.login_reopen'))).toBeTruthy()
    // 새 계정을 더하는 서비스 줄은 따로다
    expect(names(host.querySelector('[data-service="linear"]')!)).toEqual([t('settings.connections.add_account')])

    await press(button(t('common.cancel')))
    const again = await until(() => button(t('settings.connections.reconnect')))
    expect(again.disabled).toBe(false)
    expect(linear()!.textContent).toContain(t('settings.connections.status_needs_reauth'))
  })

  it('설정 → 계정: tting 로그인을 누르면 단추가 진행 상태가 되고, 이어서 줄이 기다리는 상태가 된다. 취소하면 단추로 돌아온다', async () => {
    await show(AccountPage)
    const row = () => host.querySelector('.divide-y > div')!
    const button = (name: string) => [...row().querySelectorAll('button')].find((b) => b.textContent === name)
    await press(await until(() => button(t('market.sign_out'))))
    const signIn = await until(() => button(t('market.sign_in')))
    expect(row().textContent).toContain(t('settings.account.state.signed_out'))

    await press(signIn)
    expect(signIn.disabled).toBe(true)
    expect(status(row())).toBe(t('settings.connections.login_starting'))

    await until(() => status(row()) === t('settings.connections.login_waiting'))
    expect(names(row())).toEqual(WAITING)
    expect(row().textContent).not.toContain(t('settings.account.state.signed_out'))

    await press(button(t('common.cancel')))
    await until(() => button(t('market.sign_in')))
    expect(status(row())).toBeNull()
    expect(row().textContent).toContain(t('settings.account.state.signed_out'))
  })
})
