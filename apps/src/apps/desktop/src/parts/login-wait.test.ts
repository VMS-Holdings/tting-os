// @vitest-environment jsdom
import * as React from 'react'
import { act as settle } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { PendingLogin } from '../api-types'
import { t } from '../i18n'
import { failureOf, loginOf, LoginWaiting, stillWaiting, TtingSignIn } from './login-wait'

const { act, openUrl } = vi.hoisted(() => ({ act: vi.fn(), openUrl: vi.fn(async () => undefined) }))
vi.mock('../shell/data', () => ({ act }))
vi.mock('../api', async (original) => ({ ...(await original<typeof import('../api')>()), fixtureMode: false, openUrl }))

const NOW = Date.parse('2026-12-20T09:00:00Z')
const login = (provider: string, connection: string | null = null, minutes = 15): PendingLogin => ({
  id: `login_${connection ?? provider}`,
  provider,
  connection,
  started_at: new Date(NOW).toISOString(),
  expires_at: new Date(NOW + minutes * 60_000).toISOString(),
})

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root
let host: HTMLElement
const show = (node: React.ReactNode) => settle(async () => root.render(node))
const buttons = () => [...host.querySelectorAll('button')]
const status = () => host.querySelector('[role=status]')?.getAttribute('aria-label') ?? null
const press = (b: HTMLElement | undefined) => settle(async () => b!.click())

beforeEach(() => {
  vi.useFakeTimers({ now: NOW })
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await settle(async () => root.unmount())
  host.remove()
  vi.useRealTimers()
  vi.clearAllMocks()
})

describe('브라우저에서 기다리는 로그인', () => {
  it('끝나는 시각이 지난 것은 기다리는 것이 아니다', () => {
    const logins = [login('linear', null, 15), login('notion', null, 5)]
    expect(stillWaiting(logins, NOW + 4 * 60_000)).toEqual(logins)
    expect(stillWaiting(logins, NOW + 5 * 60_000)).toEqual([logins[0]])
    expect(stillWaiting(logins, NOW + 15 * 60_000)).toEqual([])
  })

  it('다시 잇는 연결은 그 줄에, 새 계정을 더하는 로그인은 서비스 줄에 놓인다', () => {
    const again = login('linear', 'linear_browser')
    const added = login('linear')
    const logins = [again, added, login('custom')]
    expect(loginOf(logins, { connection: 'linear_browser' })).toBe(again)
    expect(loginOf(logins, { provider: 'linear' })).toBe(added)
    expect(loginOf(logins, { connection: 'notion_browser' })).toBeUndefined()
    expect(loginOf([again], { provider: 'linear' })).toBeUndefined()
  })

  it('실패한 로그인도 같은 줄에 놓인다: 다시 잇던 것은 그 연결에, 새 계정을 더하던 것은 서비스에', () => {
    const failed = (provider: string, connection: string | null = null) => ({ provider, connection, reason: 'why', at: new Date(NOW).toISOString() })
    const again = failed('linear', 'linear_browser')
    const added = failed('notion')
    expect(failureOf([again, added], { connection: 'linear_browser' })).toBe(again)
    expect(failureOf([again, added], { provider: 'notion' })).toBe(added)
    expect(failureOf([again], { provider: 'linear' })).toBeUndefined()
    expect(failureOf(undefined, { provider: 'linear' })).toBeUndefined()
  })

  it('줄에는 기다리는 상태와 「브라우저 다시 열기」 · 「취소」가 보이고, 다시 열면 같은 로그인의 주소를 연다', async () => {
    const l = login('linear')
    await show(React.createElement(LoginWaiting, { login: l }))
    expect(status()).toBe(t('settings.connections.login_waiting'))
    expect(buttons().map((b) => b.textContent)).toEqual([t('settings.connections.login_reopen'), t('common.cancel')])

    act.mockResolvedValueOnce({ url: 'https://auth.example.test/authorize?state=s1' })
    await press(buttons()[0])
    expect(act).toHaveBeenLastCalledWith('accounts.login_url', { id: l.id })
    expect(openUrl).toHaveBeenCalledExactlyOnceWith('https://auth.example.test/authorize?state=s1')

    await press(buttons()[1])
    expect(act).toHaveBeenLastCalledWith('accounts.login_cancel', { id: l.id })
    expect(openUrl).toHaveBeenCalledTimes(1)
  })
})

describe('tting 로그인 단추', () => {
  it('누르면 주소가 올 때까지 진행 상태로 보이고 다시 눌리지 않는다', async () => {
    let arrive: (o: unknown) => void = () => {}
    act.mockReturnValueOnce(new Promise((r) => (arrive = r)))
    await show(React.createElement(TtingSignIn, { login: null }))
    const [button] = buttons()
    expect(button?.textContent).toBe(t('market.sign_in'))
    expect(button?.disabled).toBe(false)

    await press(button)
    expect(button?.disabled).toBe(true)
    expect(status()).toBe(t('settings.connections.login_starting'))
    await press(button)
    expect(act).toHaveBeenCalledExactlyOnceWith('tting.sign_in', {})
    expect(openUrl).not.toHaveBeenCalled()

    // 브라우저를 연 뒤에도 줄이 기다리는 상태가 될 때까지 단추가 제 모습으로 돌아오지 않는다
    await settle(async () => arrive({ kind: 'browser', url: 'https://auth.example.test/authorize', method: 'cimd' }))
    expect(openUrl).toHaveBeenCalledExactlyOnceWith('https://auth.example.test/authorize')
    expect(buttons()[0]?.disabled).toBe(true)
    await show(React.createElement(TtingSignIn, { login: login('tting') }))
    expect(status()).toBe(t('settings.connections.login_waiting'))
    // 취소해 대기가 사라지면 바로 누를 수 있다
    await show(React.createElement(TtingSignIn, { login: null }))
    expect(buttons().map((b) => [b.textContent, b.disabled])).toEqual([[t('market.sign_in'), false]])
  })

  it('주소를 받지 못하면 단추가 바로 돌아오고, 기다리는 상태가 오지 않아도 곧 다시 눌린다', async () => {
    act.mockResolvedValueOnce(undefined)
    await show(React.createElement(TtingSignIn, { login: null }))
    await press(buttons()[0])
    expect(buttons()[0]?.disabled).toBe(false)
    expect(openUrl).not.toHaveBeenCalled()

    act.mockResolvedValueOnce({ kind: 'browser', url: 'https://auth.example.test/authorize', method: 'cimd' })
    await press(buttons()[0])
    expect(buttons()[0]?.disabled).toBe(true)
    await settle(async () => void vi.advanceTimersByTime(2000))
    expect(buttons()[0]?.disabled).toBe(false)
  })

  it('브라우저에서 기다리는 동안은 단추 대신 그 상태가 보이고, 15분이 되면 단추로 돌아온다', async () => {
    await show(React.createElement(TtingSignIn, { login: login('tting') }))
    expect(status()).toBe(t('settings.connections.login_waiting'))
    expect(buttons().map((b) => b.textContent)).toEqual([t('settings.connections.login_reopen'), t('common.cancel')])

    await settle(async () => void vi.advanceTimersByTime(15 * 60_000 - 1))
    expect(status()).toBe(t('settings.connections.login_waiting'))
    await settle(async () => void vi.advanceTimersByTime(1))
    expect(status()).toBeNull()
    expect(buttons().map((b) => b.textContent)).toEqual([t('market.sign_in')])
  })

  it('로그인이 끝나 대기가 사라지면 단추로 돌아온다', async () => {
    await show(React.createElement(TtingSignIn, { login: login('tting') }))
    await show(React.createElement(TtingSignIn, { login: null }))
    expect(buttons().map((b) => b.textContent)).toEqual([t('market.sign_in')])
  })
})
