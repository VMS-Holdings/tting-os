// 고정 자료: 이 컴퓨터의 카카오톡. 처음에는 허락이 없고, 시스템 설정을 열면 조금 뒤 허락된 것으로 본다. `?seed=kakaotalk` 은 연결을 마친 상태다.
import type { KakaoTalkStatus, TurnItem } from '../api-types'
import { changed } from './changed'
import { iso, KAKAOTALK, SLACK } from './data'
import { FixtureError, type Handlers } from './types'

const GRANT_MS = 1500
const SEND_MS = 800

const STATE: { status: KakaoTalkStatus; messages: TurnItem[] } = {
  status: { state: KAKAOTALK ? 'ready' : 'no_permission', notices: false },
  messages: [],
}
const message = (id: string, room: string, text: string, mins: number, more: Partial<TurnItem> = {}, service = 'kakaotalk'): TurnItem => ({
  kind: 'message',
  subject: `${service}:${id}`,
  title: text,
  task: null,
  detail: room,
  at: iso(mins),
  route: { screen: 'today', key: id },
  ...more,
})
if (KAKAOTALK)
  STATE.messages.push(
    message('K1', 'Mina Park', 'Thursday at 3 works for me.\nI will bring the revised quote and the June numbers.', 4),
    message('K2', 'Billing team', 'The report is ready.', 20, { error: { key: 'server.error.kakaotalk_draft', message: 'the room has an unsent draft' } }),
    message('K3', 'Leo Kim', 'Could you send the invoice again?', 35, { uncertain: true }),
  )

if (SLACK) STATE.messages.push(message('S1', '#ads-billing', '@Sam Carter the June totals are fixed. Please check the report again.', 6, {}, 'slack'))

export const status = (): KakaoTalkStatus => STATE.status
/** 보내기 전에 확인받는 글 */
export const waitingMessages = (): TurnItem[] => STATE.messages
const later = (patch: Partial<KakaoTalkStatus>, ms: number) => setTimeout(() => (Object.assign(STATE.status, patch), changed('accounts')), ms)

const sent = (m: TurnItem, id: string) => m.subject.endsWith(`:${id}`)
export const isMessage = (id: string) => STATE.messages.some((m) => sent(m, id))
/** 나가거나 지운 글은 목록에서 빠진다 */
export function takeMessage(id: string, ms = 0): void {
  setTimeout(() => {
    STATE.messages = STATE.messages.filter((m) => !sent(m, id))
    changed('outputs')
  }, ms)
}
export const sendMessage = (id: string) => {
  if (STATE.messages.find((m) => sent(m, id))?.uncertain) throw new FixtureError('conflict', 'already failed')
  takeMessage(id, SEND_MS)
}

export default {
  'kakaotalk.status': () => STATE.status,
  'kakaotalk.permit': ({ pane }) => {
    later(pane === 'full_disk' ? { notices: true } : { state: 'logged_out' }, GRANT_MS)
    return { ok: true }
  },
  'kakaotalk.launch': () => {
    later({ state: 'ready' }, GRANT_MS)
    return { ok: true }
  },
} satisfies Handlers
