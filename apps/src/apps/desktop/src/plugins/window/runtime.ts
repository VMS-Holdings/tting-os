// 보기 칸 안에서 앱 화면 코드를 그대로 쓰게 하는 연결: RPC · 이동 · 되돌리기 · 토스트 · 링크를 셸 메시지로 바꾼다.
import { sendToastsTo } from '@tting-task-manager/ui'
import { emitLocal, installFrame, type Envelope, type Transport } from '../../api'
import type { ServerEvent } from '../../api-types'
import { handleShellActions } from '../../shell/actions'
import { routeViaShell } from '../../shell/nav'
import { closeTurnsViaShell } from '../../parts/closed-turns'
import { undoViaShell } from '../../shell/undo'
import * as bridge from './bridge'

const envelope = (p: Promise<unknown>): Promise<Envelope> =>
  p.then(
    (value) => ({ ok: true as const, value }),
    (e: unknown) => ({
      ok: false as const,
      error: { code: e instanceof bridge.HostError ? e.code : 'error', message: e instanceof Error ? e.message : String(e) },
    }),
  )

const transport: Transport = {
  call: (method, args) => envelope(bridge.host(method, (args ?? {}) as Record<string, unknown>)),
  batch: async (calls) => ({ results: await Promise.all(calls.map((c) => transport.call(c.method, c.args))) }),
}

export function installRuntime(): void {
  installFrame(transport, bridge.open)
  routeViaShell(bridge.go)
  undoViaShell(bridge.undoable)
  closeTurnsViaShell(bridge.turnClosed)
  sendToastsTo(bridge.toast)
  handleShellActions(bridge.action)
  // 칸 안 어디에도 받는 곳이 없는 파일 끌기는 칸이 그 파일로 넘어가지 않게 막는다
  for (const k of ['dragover', 'drop'] as const)
    window.addEventListener(k, (e) => {
      if (e.dataTransfer?.types.includes('Files')) e.preventDefault()
    })
}

export const serverEvent = (e: unknown) => {
  if (e && typeof e === 'object' && 'kind' in e) emitLocal(e as ServerEvent)
}

const TOUR_MS = 150
let tourTimer: number | undefined

/** 셸 튜토리얼이 비출 `data-tour` 를 칸 안에서 찾아 칸 안 좌표로 알린다 */
export function followTour(target: string | null): void {
  window.clearInterval(tourTimer)
  if (!target) return
  let last = ''
  const measure = () => {
    const el = document.querySelector<HTMLElement>(`[data-tour="${CSS.escape(target)}"]`)
    const r = el?.getBoundingClientRect()
    const rect = r && r.width > 0 && r.height > 0 ? { x: r.x, y: r.y, width: r.width, height: r.height } : null
    const key = JSON.stringify(rect)
    if (key !== last) (last = key), bridge.tourRect(target, rect)
  }
  measure()
  tourTimer = window.setInterval(measure, TOUR_MS)
}
