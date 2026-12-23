// @vitest-environment jsdom
import * as React from 'react'
import { act as settle } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { ConnectOutcome } from '../../api-types'
import { t } from '../../i18n'
import { type ConnectFlow, useConnectFlow } from './connect-flow'

const { openUrl, toast } = vi.hoisted(() => ({ openUrl: vi.fn(async () => undefined), toast: vi.fn() }))
vi.mock('../../api', async (original) => ({ ...(await original<typeof import('../../api')>()), fixtureMode: false, openUrl }))
vi.mock('@tting-task-manager/ui', async (original) => ({ ...(await original<typeof import('@tting-task-manager/ui')>()), toast }))

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root
let host: HTMLElement
let flow: ConnectFlow
const onChanged = vi.fn()

function Host() {
  flow = useConnectFlow({ ways: [], mails: [], connections: null, onRecheck: () => {}, onChanged })
  return null
}

beforeEach(async () => {
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
  await settle(async () => root.render(React.createElement(Host)))
})

afterEach(async () => {
  await settle(async () => root.unmount())
  host.remove()
  vi.clearAllMocks()
})

const browser: ConnectOutcome = { kind: 'browser', url: 'https://auth.example.test/authorize', method: 'cimd' }

describe('브라우저 로그인을 시작한 뒤', () => {
  it('브라우저가 열리면 거기서 마치라고 알리고, 그 줄이 기다리게 목록을 다시 읽는다', async () => {
    let waits = false
    await settle(async () => void (waits = await flow.handle(browser)))
    expect(waits).toBe(true)
    expect(openUrl).toHaveBeenCalledExactlyOnceWith(browser.url)
    expect(toast).toHaveBeenCalledExactlyOnceWith(t('settings.connections.continue_in_browser'), { level: 'info' })
    expect(onChanged).toHaveBeenCalledTimes(1)
  })

  it('브라우저를 열지 못해도 멈추지 않고, 열지 못했다고 알린 뒤 그 줄이 기다리게 한다', async () => {
    openUrl.mockRejectedValueOnce(new Error('no browser'))
    let waits = false
    await settle(async () => void (waits = await flow.handle(browser)))
    expect(waits).toBe(true)
    expect(toast).toHaveBeenCalledExactlyOnceWith(t('settings.connections.browser_not_opened'), { level: 'error' })
    // 기다리는 줄에 「브라우저 다시 열기」가 보이게 목록을 다시 읽는다
    expect(onChanged).toHaveBeenCalledTimes(1)
  })
})
