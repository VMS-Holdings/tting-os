// 「확인할 지식」: 새로 들어온 내용이 저장된 지식과 어긋날 때만 묻는다. 맞는 쪽을 고르거나 둘 다 둔다.
// 어긋나지 않는 업무 소식은 묻지 않고 저장되어 여기 오지 않는다.
import { Button, Card, ChoiceTile, Dot, Section, toast } from '@tting-task-manager/ui'
import type { KnowledgeConflict, KnowledgeSide } from '../../api-types'
import { type MsgKey, shortDate, useT } from '../../i18n'
import { act } from '../../shell/data'
import { sourceSite } from './today'

type Resolution = 'keep_a' | 'keep_b' | 'coexist'
const SIDES: readonly { side: 'a' | 'b'; label: MsgKey; pick: Resolution }[] = [
  { side: 'a', label: 'today.conflict_new', pick: 'keep_a' },
  { side: 'b', label: 'today.conflict_saved', pick: 'keep_b' },
]

export function CheckSection({ conflicts, reload }: { conflicts: KnowledgeConflict[]; reload: () => void }) {
  const t = useT()
  const resolve = async (id: string, resolution: Resolution) => {
    if ((await act('knowledge.resolve', { id, resolution })) !== undefined) {
      toast(t('today.resolved'), { level: 'ok' })
      reload()
    }
  }
  const caption = (label: MsgKey, s: KnowledgeSide) => [t(label), sourceSite(s.source), s.at ? shortDate(s.at) : ''].filter(Boolean).join(' · ')
  return (
    <Section title={t('today.check')} count={conflicts.length} bodyClassName="flex flex-col gap-2">
      <Card className="p-1" data-testid="today-check">
        {conflicts.map((c) => (
          <div key={c.id} data-check="conflict" className="px-3 py-2">
            <div className="flex items-center gap-1.5 text-meta text-ink2">
              <Dot tone="danger" />
              {t('today.conflict')}
            </div>
            {c.reason ? <div className="mt-1 text-sub text-ink">{c.reason}</div> : null}
            <div className="mt-2 grid grid-cols-2 gap-2">
              {SIDES.map(({ side, label, pick }) => (
                <ChoiceTile key={side} wrap data-side={side} value={c[side].title} caption={caption(label, c[side])} onClick={() => void resolve(c.id, pick)} />
              ))}
            </div>
            <div className="mt-1 flex justify-end">
              <Button size="sm" variant="ghost" onClick={() => void resolve(c.id, 'coexist')}>
                {t('today.conflict_both')}
              </Button>
            </div>
          </div>
        ))}
      </Card>
    </Section>
  )
}
