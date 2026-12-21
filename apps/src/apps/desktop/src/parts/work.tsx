// 진행 중인 작업 한 줄의 글 (heading 팝오버 · 작업 현황)
import { Badge } from '@tting-task-manager/ui'
import * as React from 'react'
import type { LiveItem } from '../api-types'
import { ago, hhmm, type MsgKey, t } from '../i18n'
import { openTurns, useClosedTurns } from './closed-turns'
import { modelLabel } from './models'
import { LiveBadge, sourceName } from './task'
import { TURN_SCOPES, turnDetail, turnTitle } from './turn'

type Work = 'run' | 'chat' | 'collect' | 'job' | 'market'
const KIND: Record<Work, MsgKey> = { run: 'shell.live_run', chat: 'shell.live_chat', collect: 'shell.live_collect', job: 'shell.live_job', market: 'shell.live_market' }

function running(iso: string | null): string {
  const m = iso ? Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60_000)) : 0
  return m < 60 ? t('shell.live_for_minutes', { n: m }) : t('shell.live_for_hours', { n: Math.round(m / 60) })
}

const kindName = (i: LiveItem): string => t(i.parent ? 'shell.work_delegated' : KIND[i.kind === 'run' && !i.run ? 'chat' : (i.kind as Work)])

export const workTitle = (i: LiveItem): string => {
  if (i.turn) return turnTitle(i.turn)
  if (i.knowledge) return t('today.turn_check', { n: i.knowledge.candidates + i.knowledge.conflicts })
  return i.title ? (i.kind === 'collect' ? sourceName(i.title) : i.title) : kindName(i)
}

const when = (i: LiveItem): string =>
  i.state === 'working'
    ? running(i.at)
    : i.state === 'interrupted'
      ? t('shell.work_cut_at', { when: hhmm(i.at) })
      : i.finished_at
        ? t('shell.work_ended_at', { when: hhmm(i.finished_at) })
        : ago(i.at)

/** `Run · Claude Opus 5.5 · 8분째` */
export const workDetail = (i: LiveItem): string => {
  if (i.turn) return turnDetail(i.turn)
  if (i.knowledge) return t('today.turn_check_detail', i.knowledge)
  return [kindName(i), modelLabel(i.model), when(i)].filter(Boolean).join(' · ')
}

/** 일하는 중 · 내 차례면 「지금: …」, 실패면 그 까닭, 끝났으면 결과물 이름 */
export const workNow = (i: LiveItem | undefined): string | null =>
  i?.now ? (i.group === 'broken' ? i.now : t('chat.now', { text: i.now })) : i?.output ? t('chat.now_output', { name: i.output }) : null

export function StateBadge({ state }: { state: LiveItem['state'] }) {
  if (state === 'asked') return null
  if (state !== 'finished' && state !== 'failed') return <LiveBadge kind={state} />
  return (
    <Badge data-live={state} tone={state === 'failed' ? 'danger' : 'accent'} className="shrink-0">
      {t(state === 'failed' ? 'shell.work_failed' : 'shell.work_finished')}
    </Badge>
  )
}

/** 내 차례 가운데 이번에 닫은 것은 뺀다 (오늘 화면과 같은 수) */
export function useOpenWork(items: LiveItem[] | undefined): LiveItem[] {
  const closed = useClosedTurns()
  return React.useMemo(() => (items ?? []).filter((i) => !i.turn || openTurns([i.turn], closed).length), [items, closed])
}

/** 진행 중인 작업이 바뀌는 `changed` 범위 */
export const WORK_SCOPES = [...TURN_SCOPES, 'jobs', 'market', 'chat', 'chat_files', 'knowledge']
