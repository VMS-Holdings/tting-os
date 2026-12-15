// 「내 차례」: 내가 답해야 하는 것을 한 목록으로. 도구 승인은 여기서 답하지 않고 그 방을 연다.
import { Button, Card, Dot, EmptyState, IconButton, ListRow, Section, SkeletonList } from '@tting-os/ui'
import { ChevronDown, ChevronUp, X } from 'lucide-react'
import * as React from 'react'
import type { TurnItem, TurnKind } from '../../api-types'
import { ago, type MsgKey, useT } from '../../i18n'
import { sourceName } from '../../parts/task'
import { fromTarget, go } from '../../shell/nav'
import { approvalTitle } from '../rooms/approval'
import { page, TURN_SHOWN } from './today'

const KIND: Record<TurnKind, MsgKey> = {
  approval: 'today.turn_approval',
  question: 'today.turn_question',
  result: 'today.turn_result',
  finish: 'today.finish_ask',
  mail: 'today.turn_mail',
  reauth: 'today.turn_reauth',
  request: 'today.turn_request',
}
const UNTITLED: Record<TurnKind, MsgKey> = {
  approval: 'chat.untitled',
  question: 'tasks.untitled',
  result: 'tasks.untitled',
  finish: 'tasks.untitled',
  mail: 'today.turn_mail',
  reauth: 'today.turn_reauth',
  request: 'tasks.untitled',
}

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
}: {
  items: TurnItem[] | undefined
  knowledge: KnowledgeCount | null
  onFinish: (i: TurnItem) => void
  onDismiss: (i: TurnItem) => void
}) {
  const t = useT()
  const [all, setAll] = React.useState(false)
  const open = (i: TurnItem) => {
    const to = fromTarget(i.route)
    if (to) go(to)
  }
  /** 무엇인지 · 덧붙는 한마디 · 얼마나 됐는지 */
  const about = (i: TurnItem): string => {
    const parts: (string | null)[] = [t(KIND[i.kind])]
    // 설명이 없으면 도구 이름만 온다. 이름 그대로 보이지 않고 무엇을 묻는지로 바꾼다
    if (i.kind === 'approval' && i.detail) parts.push(/^[\w.-]+$/.test(i.detail) ? approvalTitle(i.detail, t) : i.detail)
    if (i.kind === 'request' && i.detail) parts.push(sourceName(i.detail.replace(/^plugin:/, '')))
    if (i.kind === 'mail') {
      if (i.detail) parts.push(t('today.turn_to', { names: i.detail }))
      if (i.author && i.author !== 'app') parts.push(t('today.turn_by_ai'))
      if (i.uncertain) parts.push(t('today.turn_uncertain'))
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
            leading={<Dot tone={i.kind === 'reauth' ? 'warn' : 'accent'} label={t(KIND[i.kind])} />}
            title={i.title ?? t(UNTITLED[i.kind])}
            subtitle={about(i)}
            actions={
              <>
                {i.kind === 'finish' ? (
                  <Button size="sm" variant="primary" onClick={() => onFinish(i)}>
                    {t('common.done')}
                  </Button>
                ) : null}
                <Button size="sm" onClick={() => open(i)}>
                  {t('common.open')}
                </Button>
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
            leading={<Dot tone="warn" label={t('today.check')} />}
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
    </Section>
  )
}
