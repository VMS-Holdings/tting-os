// 정리: 할 일 · Run 기록으로 만든 주간 · 월간 · 분기 요약 (읽기 전용)
import { BulletList, Button, Card, ErrorLine, IconButton, ScrollArea, Section, Segmented, SkeletonList } from '@tting-task-manager/ui'
import { ChevronLeft, ChevronRight, Copy } from 'lucide-react'
import * as React from 'react'
import { localDay, useT, ymd } from '../../i18n'
import { copyText } from '../../shell/clipboard'
import { useLatest } from '../../shell/data'

type Period = 'weekly' | 'monthly' | 'quarterly'

function shift(date: string, period: Period, dir: number): string {
  const d = new Date(`${date}T00:00:00`)
  if (period === 'weekly') d.setDate(d.getDate() + 7 * dir)
  else d.setMonth(d.getMonth() + (period === 'monthly' ? 1 : 3) * dir)
  return ymd(d)
}

export function SummaryView({ date: initial, active }: { date: string | undefined; active: boolean }) {
  const t = useT()
  const [period, setPeriod] = React.useState<Period>('weekly')
  const [date, setDate] = React.useState(initial ?? localDay())

  React.useEffect(() => {
    if (initial) setDate(initial)
  }, [initial])

  const notes = useLatest('app.notes', { period, date }, { active, scopes: ['tasks', 'notes'] })

  return (
    <ScrollArea className="h-full">
      <div className="mx-auto flex max-w-page-read flex-col gap-4 px-8 py-6">
        <div className="flex items-end gap-3">
          <div className="min-w-0 flex-1">
            <h2 className="text-title font-semibold tracking-tight text-ink">{t('note.summary')}</h2>
            <p className="mt-0.5 text-meta text-ink2">{t('note.summary_desc')}</p>
          </div>
          <Button size="sm" onClick={() => notes.data && void copyText(notes.data.slack_text)} disabled={!notes.data}>
            <Copy />
            {t('common.copy_for_slack')}
          </Button>
        </div>
        <div className="flex items-center gap-1.5">
          <Segmented<Period>
            aria-label={t('note.summary')}
            value={period}
            onChange={setPeriod}
            options={[
              { value: 'weekly', label: t('note.weekly') },
              { value: 'monthly', label: t('note.monthly') },
              { value: 'quarterly', label: t('note.quarterly') },
            ]}
          />
          <div className="flex-1" />
          <IconButton label={t('note.prev')} onClick={() => setDate((d) => shift(d, period, -1))}>
            <ChevronLeft />
          </IconButton>
          <Button size="sm" variant="ghost" onClick={() => setDate(localDay())}>
            {t('note.current')}
          </Button>
          <IconButton label={t('note.next')} onClick={() => setDate((d) => shift(d, period, 1))} disabled={date >= localDay()}>
            <ChevronRight />
          </IconButton>
        </div>
        {notes.error ? (
          <ErrorLine onRetry={notes.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}
          </ErrorLine>
        ) : !notes.data ? (
          <SkeletonList rows={8} />
        ) : (
          <Card>
            <div className="border-b border-line px-5 py-3.5">
              <h3 className="text-body font-semibold text-ink">{notes.data.title}</h3>
            </div>
            <div className="flex flex-col gap-5 px-5 py-4">
              {notes.data.sections.map((s) => (
                <Section key={s.heading} title={s.heading} count={s.lines.length}>
                  {s.lines.length ? <BulletList lines={s.lines} /> : <div className="text-sub text-ink2">{t('common.none')}</div>}
                </Section>
              ))}
            </div>
          </Card>
        )}
      </div>
    </ScrollArea>
  )
}
