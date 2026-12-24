// 「해결 시도하기」: 화면에 뜬 오류를 새 일반 대화의 입력에 채워 연다. 보내는 것은 사용자가 한다.
import { ErrorHelpProvider } from '@tting-task-manager/ui'
import * as React from 'react'
import { failuresOf, type ResultOf } from '../api'
import type { FailedCall } from '../api-types'
import { type MsgKey, t, useT } from '../i18n'
import { fillDraft } from '../parts/draft'
import { act } from './data'
import { chatRoute, go, peekRoute, type Route, type ScreenId, toHash } from './nav'

const SCREEN_NAMES: Partial<Record<ScreenId, MsgKey>> = {
  today: 'shell.nav_today',
  tasks: 'shell.nav_tasks',
  note: 'shell.nav_note',
  rooms: 'shell.nav_rooms',
  chats: 'shell.nav_chats',
  graph: 'shell.nav_graph',
  trigger: 'shell.nav_trigger',
  people: 'shell.nav_people',
  mail: 'shell.nav_mail',
  help: 'shell.nav_help',
  plugins: 'shell.nav_plugins',
  plugin: 'shell.nav_plugins',
  market: 'shell.nav_market',
  settings: 'shell.nav_settings',
}

const two = (n: number) => String(n).padStart(2, '0')
const clock = (d: Date) => `${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`
const stamp = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${clock(d)}`
const oneLine = (s: string) => s.replace(/\s*\n\s*/g, ' · ').trim()

/** 입력에 채워 둘 글. 고쳐 보낼 수 있게 앱 언어로 쓴다 */
export function errorDraft(got: Pick<ResultOf<'chat.error_help'>, 'text' | 'failures' | 'log'>, at: { route: Route | null; time: Date }): string {
  const name = at.route && SCREEN_NAMES[at.route.screen]
  const lines = [
    t('common.fix_error_ask'),
    '',
    `- ${t('common.fix_error_text')}: ${oneLine(got.text)}`,
    at.route ? `- ${t('common.fix_error_screen')}: ${name ? `${t(name)} ` : ''}\`${toHash(at.route)}\`` : `- ${t('common.fix_error_screen')}: ${t('common.fix_error_desk')}`,
    `- ${t('common.fix_error_time')}: ${stamp(at.time)}`,
    ...got.failures.map((f) => `- ${t('common.fix_error_failed')}: \`${f.method}\` ${clock(new Date(f.at))} · ${oneLine(f.message)}`),
  ]
  for (const x of got.log) {
    lines.push('', `${t('common.fix_error_log', { file: x.file })}`, '```', ...x.lines.map((l) => l.replaceAll('```', "'''")), '```')
  }
  if (!got.log.length) lines.push(`- ${t('common.fix_error_no_log')}`)
  return lines.join('\n')
}

/** 바탕화면 창에서 온 것은 그 창이 기억한 실패를 함께 받는다 */
export interface ErrorHelpAsk {
  text: string
  failures: FailedCall[]
  desk?: boolean
}

let opening = false
export async function openErrorHelp({ text, failures, desk }: ErrorHelpAsk): Promise<void> {
  if (opening) return
  opening = true
  const at = { route: desk ? null : peekRoute(), time: new Date() }
  try {
    const got = await act('chat.error_help', { text, failures })
    if (!got) return
    fillDraft(`room:${got.session.id}`, errorDraft(got, at))
    go(chatRoute(got.session.id))
  } finally {
    opening = false
  }
}

export const isErrorHelpAsk = (v: unknown): v is ErrorHelpAsk =>
  typeof v === 'object' && v !== null && typeof (v as ErrorHelpAsk).text === 'string' && Array.isArray((v as ErrorHelpAsk).failures)

/** 창마다 여는 길이 다르다: 앱 창은 바로, 보기 칸은 셸에, 바탕화면 창은 앱 창에 맡긴다 */
export function ErrorHelp({ onHelp, children }: { onHelp: (ask: ErrorHelpAsk) => void; children: React.ReactNode }) {
  const tr = useT()
  const label = tr('common.fix_error')
  const open = React.useRef(onHelp)
  React.useLayoutEffect(() => void (open.current = onHelp))
  const value = React.useMemo(() => ({ label, onHelp: (text: string) => open.current({ text, failures: failuresOf(text) }) }), [label])
  return <ErrorHelpProvider value={value}>{children}</ErrorHelpProvider>
}
