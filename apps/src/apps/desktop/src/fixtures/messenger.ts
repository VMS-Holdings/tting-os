// 고정 자료: 이 컴퓨터의 카카오톡 · Teams · LINE · WhatsApp · Apple 메시지. 처음에는 허락이 없고, 시스템 설정을 열면 조금 뒤 허락된 것으로 본다. `?seed=kakaotalk` · `?seed=teams` 는 연결을 마친 상태다.
import type { LocalApp, LocalAppStatus, TurnItem } from '../api-types'
import { changed } from './changed'
import { FIGMA, iso, KAKAOTALK, SLACK, TEAMS } from './data'
import { FixtureError, type Handlers } from './types'

const GRANT_MS = 1500
const SEND_MS = 800

const STATE: { apps: Record<LocalApp, LocalAppStatus>; messages: TurnItem[] } = {
  apps: {
    kakaotalk: { state: KAKAOTALK ? 'connected' : 'needs_permission', accessibility: KAKAOTALK, full_disk: false, sends: true },
    teams: { state: TEAMS ? 'connected' : 'needs_permission', accessibility: false, full_disk: TEAMS, sends: true },
    line: { state: 'needs_permission', accessibility: false, full_disk: false, sends: false },
    whatsapp: { state: 'needs_permission', accessibility: false, full_disk: false, sends: false },
    apple_messages: { state: 'needs_permission', accessibility: false, full_disk: false, sends: false },
  },
  messages: [],
}
/** 읽는 데 꼭 필요한 허락 */
const NEEDS: Record<LocalApp, 'accessibility' | 'full_disk'> = { kakaotalk: 'accessibility', teams: 'full_disk', line: 'full_disk', whatsapp: 'full_disk', apple_messages: 'full_disk' }
/** 허락한 뒤의 상태. 메시지 앱은 이미 로그인되어 있다 */
const NEXT: Record<LocalApp, LocalAppStatus['state']> = { kakaotalk: 'logged_out', teams: 'logged_out', line: 'not_running', whatsapp: 'logged_out', apple_messages: 'connected' }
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
if (FIGMA) STATE.messages.push(message('F1', 'Billing page · Invoice table', 'The row height is 48 here and 44 on the other pages. Which one should we use?', 6, {}, 'figma'))
if (TEAMS)
  STATE.messages.push(
    message('T1', 'Mina Park', 'The draft is in the shared folder.\nCould you look at page 3 before Friday?', 4, {}, 'teams'),
    message('T2', 'Launch crew', 'I moved the review to 4 pm.', 12, { error: { key: 'server.error.teams_send_permission', message: 'Accessibility permission is off' } }, 'teams'),
  )

export const statusOf = (app: LocalApp): LocalAppStatus => STATE.apps[app]
/** 보내기 전에 확인받는 글 */
export const waitingMessages = (): TurnItem[] => STATE.messages
const later = (app: LocalApp, patch: Partial<LocalAppStatus>) => setTimeout(() => (Object.assign(STATE.apps[app], patch), changed('accounts')), GRANT_MS)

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
  'local_app.status': ({ app }) => ({ ...STATE.apps[app] }),
  'local_app.permit': ({ app, pane }) => {
    later(app, { [pane]: true, ...(pane === NEEDS[app] ? { state: NEXT[app] } : {}) })
    return { ok: true }
  },
  'local_app.launch': ({ app }) => {
    later(app, { state: 'connected' })
    return { ok: true }
  },
} satisfies Handlers
