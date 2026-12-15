// 「확인할 지식」: 후보 지식 · 충돌. 처음에는 몇 개만 보이고 더보기로 늘린다.
import { Button, Card, ChoiceTile, Dot, IconButton, ListRow, Section, toast } from '@tting-os/ui'
import { Check, ChevronDown, Pin, X } from 'lucide-react'
import * as React from 'react'
import { type MsgKey, useT } from '../../i18n'
import { act } from '../../shell/data'
import { CHECK_MORE, CHECK_SHOWN, type CheckEntry, page } from './today'

type Verdict = 'confirm' | 'reject' | 'pin'
const REVIEWED: Record<Verdict, MsgKey> = { confirm: 'today.reviewed_confirm', reject: 'today.reviewed_reject', pin: 'today.reviewed_pin' }

export function CheckSection({ entries, reload }: { entries: CheckEntry[]; reload: () => void }) {
  const t = useT()
  const [shown, setShown] = React.useState(CHECK_SHOWN)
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
  const { head, rest } = page(entries, shown)
  return (
    <Section title={t('today.check')} count={entries.length}>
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
            <ListRow
              key={e.item.id}
              data-check="candidate"
              interactive={false}
              leading={<Dot tone="warn" label={t('today.candidate')} />}
              title={e.item.title}
              subtitle={[e.item.topic, e.item.body].filter(Boolean).join(' — ')}
              actions={
                <>
                  <IconButton size="sm" label={t('today.confirm')} onClick={() => void review(e.item.id, 'confirm')}>
                    <Check />
                  </IconButton>
                  <IconButton size="sm" label={t('today.pin')} onClick={() => void review(e.item.id, 'pin')}>
                    <Pin />
                  </IconButton>
                  <IconButton size="sm" label={t('today.reject')} onClick={() => void review(e.item.id, 'reject')}>
                    <X />
                  </IconButton>
                </>
              }
            />
          ),
        )}
        {rest > 0 ? (
          <Button size="sm" variant="ghost" className="w-full justify-start" onClick={() => setShown(shown + CHECK_MORE)} data-testid="today-check-more">
            <ChevronDown />
            {t('today.turn_more', { n: rest })}
          </Button>
        ) : null}
      </Card>
    </Section>
  )
}
