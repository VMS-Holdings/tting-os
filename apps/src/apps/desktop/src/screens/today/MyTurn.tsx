// 「내 차례」: 내가 답해야 하는 것을 한 목록으로
import { Button, Card, Dot, EmptyState, ListRow, Section, SkeletonList } from '@tting-task-manager/ui'
import { ChevronDown, ChevronUp } from 'lucide-react'
import * as React from 'react'
import type { TurnItem } from '../../api-types'
import { useT } from '../../i18n'
import { LiveBadge } from '../../parts/task'
import { isLive, TurnActions, turnDetail, turnTitle, useOpenTurn } from '../../parts/turn'
import { page, TURN_SHOWN } from './today'

export interface KnowledgeCount {
  total: number
  candidates: number
  conflicts: number
  onShow: () => void
}

export function MyTurnSection({ items, knowledge, onDone }: { items: TurnItem[] | undefined; knowledge: KnowledgeCount | null; onDone: () => void }) {
  const t = useT()
  const [all, setAll] = React.useState(false)
  const { open, dialog } = useOpenTurn(onDone)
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
            title={turnTitle(i)}
            subtitle={turnDetail(i)}
            meta={isLive(i.kind) ? <LiveBadge kind={i.kind} /> : undefined}
            actions={<TurnActions item={i} onOpen={() => open(i)} onDone={onDone} />}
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
      {dialog}
    </Section>
  )
}
