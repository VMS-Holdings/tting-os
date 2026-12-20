// 「확인할 지식」: 후보 지식 · 충돌. 처음에는 몇 개만 보이고 더보기로 늘린다.
// 7일 넘게 기다린 후보는 아래 묶음에 오래된 것부터 따로 두고, 한꺼번에 보관할 수 있다.
import { Button, Card, ChoiceTile, Dot, IconButton, ListRow, Section, toast } from '@tting-task-manager/ui'
import { Archive, Check, ChevronDown, Pin, X } from 'lucide-react'
import * as React from 'react'
import type { KnowledgeCandidate, KnowledgeStale } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { act } from '../../shell/data'
import { CHECK_MORE, CHECK_SHOWN, type CheckEntry, page } from './today'

type Verdict = 'confirm' | 'reject' | 'pin'
const REVIEWED: Record<Verdict, MsgKey> = { confirm: 'today.reviewed_confirm', reject: 'today.reviewed_reject', pin: 'today.reviewed_pin' }

export function CheckSection({ entries, stale, reload }: { entries: CheckEntry[]; stale: KnowledgeStale; reload: () => void }) {
  const t = useT()
  const [shown, setShown] = React.useState(CHECK_SHOWN)
  const [staleShown, setStaleShown] = React.useState(CHECK_SHOWN)
  const review = async (id: string, verdict: Verdict) => {
    if ((await act('knowledge.review', { id, verdict })) !== undefined) {
      toast(t(REVIEWED[verdict]), { level: 'ok' })
      reload()
    }
  }
  const resolve = async (id: string, resolution: string) => {
    if ((await act('knowledge.resolve', { id, resolution })) !== undefined) {
      toast(t('today.resolved'), { level: 'ok' })
      reload()
    }
  }
  const archiveStale = async () => {
    const r = await act('knowledge.archive_stale', {})
    if (r !== undefined) {
      toast(t('today.stale_archived', { n: r.archived }), { level: 'ok' })
      reload()
    }
  }
  const candidate = (item: KnowledgeCandidate, mark: 'candidate' | 'stale') => (
    <ListRow
      key={item.id}
      data-check={mark}
      interactive={false}
      leading={<Dot tone="warn" label={t('today.candidate')} />}
      title={item.title}
      subtitle={[item.topic, item.body].filter(Boolean).join(' — ')}
      actions={
        <>
          <IconButton size="sm" label={t('today.confirm')} onClick={() => void review(item.id, 'confirm')}>
            <Check />
          </IconButton>
          <IconButton size="sm" label={t('today.pin')} onClick={() => void review(item.id, 'pin')}>
            <Pin />
          </IconButton>
          <IconButton size="sm" label={t('today.reject')} onClick={() => void review(item.id, 'reject')}>
            <X />
          </IconButton>
        </>
      }
    />
  )
  const { head, rest } = page(entries, shown)
  const old = page(stale.candidates, staleShown)
  return (
    <Section title={t('today.check')} count={entries.length || undefined} bodyClassName="flex flex-col gap-2">
      {entries.length ? (
        <Card className="p-1" data-testid="today-check">
          {head.map((e) =>
            e.kind === 'conflict' ? (
              <div key={e.item.id} data-check="conflict" className="px-3 py-2">
                <div className="flex items-center gap-1.5 text-meta text-ink2">
                  <Dot tone="danger" />
                  {t('today.conflict')}
                </div>
                <div className="mt-1 text-sub text-ink">{e.item.title}</div>
                <div className="mt-2 grid grid-cols-2 gap-2">
                  {(['a', 'b'] as const).map((side) => (
                    <ChoiceTile key={side} value={e.item[side].value} caption={e.item[side].source} onClick={() => void resolve(e.item.id, side)} />
                  ))}
                </div>
              </div>
            ) : (
              candidate(e.item, 'candidate')
            ),
          )}
          {rest > 0 ? (
            <Button size="sm" variant="ghost" className="w-full justify-start" onClick={() => setShown(shown + CHECK_MORE)} data-testid="today-check-more">
              <ChevronDown />
              {t('today.turn_more', { n: rest })}
            </Button>
          ) : null}
        </Card>
      ) : null}
      {stale.count > 0 ? (
        <Card className="p-1" data-testid="today-check-stale">
          <div className="flex items-center gap-2 py-1 pr-1 pl-3">
            <span className="min-w-0 flex-1 text-meta text-ink2">{t('today.stale', { n: stale.count })}</span>
            <Button size="sm" variant="ghost" onClick={() => void archiveStale()} data-testid="today-check-archive">
              <Archive />
              {t('today.stale_archive')}
            </Button>
          </div>
          {old.head.map((item) => candidate(item, 'stale'))}
          {old.rest > 0 ? (
            <Button size="sm" variant="ghost" className="w-full justify-start" onClick={() => setStaleShown(staleShown + CHECK_MORE)} data-testid="today-check-stale-more">
              <ChevronDown />
              {t('today.turn_more', { n: old.rest })}
            </Button>
          ) : null}
        </Card>
      ) : null}
    </Section>
  )
}
