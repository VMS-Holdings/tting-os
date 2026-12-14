// Notes: 주 · 월 · 분기 자동 정리 + 날짜 · 사람별 타임라인
import {
  BulletList,
  Button,
  Card,
  EmptyState,
  ErrorLine,
  FilterChip,
  IconButton,
  PageHeader,
  ScrollArea,
  Section,
  Segmented,
  SkeletonList,
} from '@tting-os/ui'
import { ChevronLeft, ChevronRight, Copy, NotebookPen } from 'lucide-react'
import * as React from 'react'
import { localDay, type MsgKey, shortDate, useT, ymd } from '../../i18n'
import { TimelineEntries } from '../../parts/timeline'
import { useLatest } from '../../shell/data'
import { copyText } from '../../shell/clipboard'
import type { ScreenProps } from '../../shell/nav'

type Period = 'weekly' | 'monthly' | 'quarterly'


function shift(date: string, period: Period, dir: number): string {
  const d = new Date(`${date}T00:00:00`)
  if (period === 'weekly') d.setDate(d.getDate() + 7 * dir)
  else d.setMonth(d.getMonth() + (period === 'monthly' ? 1 : 3) * dir)
  return ymd(d)
}

/** 오른쪽 타임라인이 보이는 날 수 */
const TIMELINE_DAYS = 14
const WEEKDAY: MsgKey[] = ['notes.wd0', 'notes.wd1', 'notes.wd2', 'notes.wd3', 'notes.wd4', 'notes.wd5', 'notes.wd6']

export default function NotesScreen({ route, active }: ScreenProps) {
  const t = useT()
  const [period, setPeriod] = React.useState<Period>('weekly')
  const [date, setDate] = React.useState(route.date ?? localDay())
  const [person, setPerson] = React.useState<string | null>(null)

  // 검색의 날짜 결과로 들어오면 그 날짜로
  React.useEffect(() => {
    if (route.date) setDate(route.date)
  }, [route.date])

  const notes = useLatest('app.notes', { period, date }, { active, scopes: ['tasks', 'notes'] })
  const to = localDay()
  const from = localDay(1 - TIMELINE_DAYS)
  const members = useLatest('app.members', {}, { active })
  const people = members.data?.people ?? []
  const timeline = useLatest('app.timeline', { from, to, ...(person ? { person } : {}) }, { active, scopes: ['tasks', 'notes'] })


  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('notes.title')}
        description={t('notes.desc')}
        actions={
          <>
            <Segmented<Period>
              aria-label={t('notes.title')}
              value={period}
              onChange={setPeriod}
              options={[
                { value: 'weekly', label: t('notes.weekly') },
                { value: 'monthly', label: t('notes.monthly') },
                { value: 'quarterly', label: t('notes.quarterly') },
              ]}
            />
            <IconButton label={t('notes.prev')} onClick={() => setDate((d) => shift(d, period, -1))}>
              <ChevronLeft />
            </IconButton>
            <Button size="sm" variant="ghost" onClick={() => setDate(localDay())}>
              {t('notes.current')}
            </Button>
            <IconButton label={t('notes.next')} onClick={() => setDate((d) => shift(d, period, 1))} disabled={date >= localDay()}>
              <ChevronRight />
            </IconButton>
            <Button size="sm" onClick={() => notes.data && void copyText(notes.data.slack_text)} disabled={!notes.data}>
              <Copy />
              {t('common.copy_for_slack')}
            </Button>
          </>
        }
      />
      <div className="flex min-h-0 flex-1">
        <ScrollArea className="min-w-0 flex-1">
          <div className="mx-auto max-w-page-read px-6 py-5">
            {notes.error ? (
              <ErrorLine onRetry={notes.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine>
            ) : !notes.data ? (
              <SkeletonList rows={8} />
            ) : (
              <Card>
                <div className="border-b border-line px-5 py-3.5">
                  <h2 className="text-body font-semibold text-ink">{notes.data.title}</h2>
                </div>
                <div className="flex flex-col gap-5 px-5 py-4">
                  {notes.data.sections.map((s) => (
                    <Section key={s.heading} title={s.heading} count={s.lines.length}>
                      {s.lines.length ? (
                        <BulletList lines={s.lines} />
                      ) : (
                        <div className="text-sub text-ink2">{t('common.none')}</div>
                      )}
                    </Section>
                  ))}
                </div>
              </Card>
            )}
          </div>
        </ScrollArea>
        <aside className="flex w-pane-xl shrink-0 flex-col border-l border-line">
          <div className="shrink-0 px-5 pt-4 pb-2">
            <div className="text-sub font-semibold text-ink">{t('notes.timeline')}</div>
            <div className="text-meta text-ink2">{t('notes.timeline_desc')}</div>
            <div className="mt-3 flex flex-wrap gap-1.5">
              <FilterChip active={person === null} onClick={() => setPerson(null)}>
                {t('notes.everyone')}
              </FilterChip>
              {people.map((p) => (
                <FilterChip key={p.handle} active={person === p.handle} onClick={() => setPerson(p.handle)}>
                  {p.name}
                </FilterChip>
              ))}
            </div>
          </div>
          <ScrollArea className="min-h-0 flex-1">
            <div className="px-5 pt-2 pb-6">
              {timeline.error ? (
                <ErrorLine onRetry={timeline.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine>
              ) : !timeline.data ? (
                <SkeletonList rows={6} />
              ) : !timeline.data.days.length ? (
                <EmptyState compact icon={<NotebookPen />} title={t('notes.no_entries')} />
              ) : (
                timeline.data.days.map((d) => {
                  const wd = new Date(`${d.date}T00:00:00`).getDay()
                  const focus = route.date === d.date
                  return (
                    <div key={d.date} className="mb-2">
                      <div className={focus ? 'mb-2 rounded-sm bg-accent-soft px-2 py-0.5 text-meta font-semibold text-ink' : 'mb-2 px-2 text-meta font-semibold text-ink2'}>
                        {t('notes.weekday', { date: shortDate(d.date), wd: t(WEEKDAY[wd]!) })}
                      </div>
                      <TimelineEntries entries={d.entries} who={(h) => people.find((p) => p.handle === h)?.name ?? h} />
                    </div>
                  )
                })
              )}
            </div>
          </ScrollArea>
        </aside>
      </div>
    </div>
  )
}
