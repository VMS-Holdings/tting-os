// 「내 차례」: 내가 답해야 하는 것을 한 목록으로. 도구 승인은 여기서 답하지 않고 그 방을 연다.
import { Button, Card, Dot, EmptyState, IconButton, ListRow, Section, SkeletonList } from '@tting-task-manager/ui'
import { ChevronDown, ChevronUp, X } from 'lucide-react'
import * as React from 'react'
import type { TurnItem, TurnKind } from '../../api-types'
import { ago, type MsgKey, tKey, useT } from '../../i18n'
import { DecideButtons, ReceivedDialog } from '../../parts/received'
import { LiveBadge, sourceName } from '../../parts/task'
import { fromTarget, go } from '../../shell/nav'
import { approvalTitle } from '../rooms/approval'
import { messengerOf, page, TURN_SHOWN } from './today'

/** 승인 · 질문 · 결과 확인은 다른 화면과 같은 표시(LiveBadge)를 붙이고, 나머지는 무엇인지 글로 적는다 */
type Asked = Exclude<TurnKind, 'approval' | 'question' | 'result'>
const isLive = (k: TurnKind): k is Exclude<TurnKind, Asked> => k === 'approval' || k === 'question' || k === 'result'
const KIND: Record<Asked, MsgKey> = {
  finish: 'today.finish_ask',
  mail: 'today.turn_mail',
  message: 'today.turn_message',
  reauth: 'today.turn_reauth',
  request: 'today.turn_request',
  intake: 'today.turn_intake',
}
const UNTITLED: Record<TurnKind, MsgKey> = {
  approval: 'chat.untitled',
  question: 'tasks.untitled',
  result: 'tasks.untitled',
  finish: 'tasks.untitled',
  mail: 'today.turn_mail',
  message: 'today.turn_message',
  reauth: 'today.turn_reauth',
  request: 'tasks.untitled',
  intake: 'tasks.untitled',
}

const INTAKE = 'intake:'
const serviceOf = (i: TurnItem) => (i.kind === 'message' ? { service: tKey(`server.provider.${messengerOf(i)}`) } : undefined)

export interface KnowledgeCount {
  total: number
  candidates: number
  conflicts: number
  onShow: () => void
}

export function MyTurnSection({
  items,
  knowledge,
  onFinish,
  onDismiss,
  onDecided,
}: {
  items: TurnItem[] | undefined
  knowledge: KnowledgeCount | null
  onFinish: (i: TurnItem) => void
  onDismiss: (i: TurnItem) => void
  onDecided: () => void
}) {
  const t = useT()
  const [all, setAll] = React.useState(false)
  const [asked, setAsked] = React.useState<string | null>(null)
  const open = (i: TurnItem) => {
    if (i.kind === 'intake') return setAsked(i.subject.slice(INTAKE.length))
    const to = fromTarget(i.route)
    if (to) go(to)
  }
  /** 무엇인지 · 덧붙는 한마디 · 얼마나 됐는지 */
  const about = (i: TurnItem): string => {
    const parts: (string | null)[] = isLive(i.kind) ? [] : [t(KIND[i.kind], serviceOf(i))]
    // 설명이 없으면 도구 이름만 온다. 이름 그대로 보이지 않고 무엇을 묻는지로 바꾼다
    if (i.kind === 'approval' && i.detail) parts.push(/^[\w.-]+$/.test(i.detail) ? approvalTitle(i.detail, t) : i.detail)
    if (i.kind === 'request' && i.detail) parts.push(sourceName(i.detail.replace(/^plugin:/, '')))
    if (i.kind === 'intake') parts.push(i.detail ? sourceName(i.detail) : null, i.from ?? null)
    if (i.kind === 'mail') {
      if (i.detail) parts.push(t('today.turn_to', { names: i.detail }))
      if (i.author && i.author !== 'app') parts.push(t('today.turn_by_ai'))
      if (i.uncertain) parts.push(t('today.turn_uncertain'))
    }
    if (i.kind === 'message') {
      if (i.detail) parts.push(t('today.turn_message_to', { room: i.detail }))
      parts.push(t('today.turn_by_ai'))
      if (i.uncertain) parts.push(t('today.turn_uncertain'))
      else if (i.error) parts.push(t('today.turn_message_failed'))
    }
    parts.push(ago(i.at))
    return parts.filter(Boolean).join(' · ')
  }
  const { head, rest } = page(items ?? [], all ? Number.MAX_SAFE_INTEGER : TURN_SHOWN)
  const count = (items?.length ?? 0) + (knowledge ? 1 : 0)
  return (
    <Section title={t('today.turn')} count={items ? count : undefined}>
      <Card className="p-1" data-tour="today-turn" data-testid="my-turn">
        {!items ? <SkeletonList rows={3} className="p-2" /> : null}
        {items && count === 0 ? <EmptyState compact title={t('today.turn_empty')} /> : null}
        {head.map((i) => (
          <ListRow
            key={i.subject}
            data-turn={i.kind}
            leading={<Dot tone="accent" />}
            title={i.title ?? t(UNTITLED[i.kind], serviceOf(i))}
            subtitle={about(i)}
            meta={isLive(i.kind) ? <LiveBadge kind={i.kind} /> : undefined}
            actions={
              <>
                {i.kind === 'finish' ? (
                  <Button size="sm" variant="primary" onClick={() => onFinish(i)}>
                    {t('common.done')}
                  </Button>
                ) : null}
                {i.kind === 'intake' ? (
                  <DecideButtons id={i.subject.slice(INTAKE.length)} verdict="unsure" onDecided={onDecided} />
                ) : (
                  <Button size="sm" onClick={() => open(i)}>
                    {t('common.open')}
                  </Button>
                )}
                {i.kind === 'finish' ? (
                  <IconButton size="sm" label={t('common.close')} onClick={() => onDismiss(i)}>
                    <X />
                  </IconButton>
                ) : null}
              </>
            }
            onClick={() => open(i)}
          />
        ))}
        {items && (rest > 0 || all) && items.length > TURN_SHOWN ? (
          <Button size="sm" variant="ghost" className="w-full justify-start" onClick={() => setAll(!all)} data-testid="my-turn-more">
            {all ? <ChevronUp /> : <ChevronDown />}
            {all ? t('today.turn_less') : t('today.turn_more', { n: rest })}
          </Button>
        ) : null}
        {knowledge ? (
          <ListRow
            data-turn="knowledge"
            leading={<Dot tone="accent" />}
            title={t('today.turn_check', { n: knowledge.total })}
            subtitle={t('today.turn_check_detail', { candidates: knowledge.candidates, conflicts: knowledge.conflicts })}
            actions={
              <Button size="sm" onClick={knowledge.onShow}>
                {t('today.turn_check_show')}
              </Button>
            }
            onClick={knowledge.onShow}
          />
        ) : null}
      </Card>
      {asked ? (
        <ReceivedDialog
          id={asked}
          onClose={() => setAsked(null)}
          onDecided={() => {
            setAsked(null)
            onDecided()
          }}
        />
      ) : null}
    </Section>
  )
}
