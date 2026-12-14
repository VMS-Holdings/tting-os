// Members: 팀원별 열린 할 일 · 스크럼 · 이번 주 기록 (왼쪽 명부 · 오른쪽 상세)
import {
  Avatar,
  Badge,
  Card,
  CountBadge,
  EmptyState,
  ErrorLine,
  ListRow,
  PageHeader,
  ScrollArea,
  Section,
  SidebarSection,
  SkeletonList,
  Stat,
} from '@tting-os/ui'
import { Users } from 'lucide-react'
import * as React from 'react'
import type { Person } from '../../api-types'
import { localDay, shortDate, useT } from '../../i18n'
import { TimelineEntries } from '../../parts/timeline'
import { ScrumEditor } from '../../parts/scrum'
import { StatusIcon, TaskMenu, TaskMeta } from '../../parts/task'
import { useLatest } from '../../shell/data'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'

/** 이번 주 기록이 보이는 날 수 */
const WEEK_DAYS = 7

export default function MembersScreen({ active }: ScreenProps) {
  const t = useT()
  const members = useLatest('app.members', {}, { active, scopes: ['tasks', 'members'] })
  const people = members.data?.people ?? []
  const [pick, setPick] = React.useState<string | null>(null)
  const cur = people.find((p) => p.handle === pick) ?? people.find((p) => p.me) ?? people[0]

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader title={t('members.title')} description={t('members.description', { n: people.length })} />
      {members.error ? (
        <div className="px-6 py-4">
          <ErrorLine onRetry={members.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {members.error}
          </ErrorLine>
        </div>
      ) : !members.data ? (
        <div className="px-6 py-4">
          <SkeletonList rows={5} />
        </div>
      ) : (
        <div className="flex min-h-0 flex-1">
          <nav aria-label={t('members.people')} className="w-pane-sm shrink-0 overflow-y-auto border-r border-line px-2 py-2">
            <SidebarSection title={t('members.people')}>
              {people.map((p) => (
                <ListRow
                  key={p.handle}
                  selected={cur?.handle === p.handle}
                  leading={<Avatar name={p.name} />}
                  title={p.name}
                  subtitle={`@${p.handle}`}
                  meta={
                    <>
                      {p.me ? <Badge tone="outline">{t('members.me')}</Badge> : null}
                      <CountBadge n={p.open.length} />
                    </>
                  }
                  onClick={() => setPick(p.handle)}
                />
              ))}
            </SidebarSection>
          </nav>
          {cur ? <PersonDetail key={cur.handle} p={cur} active={active} /> : <EmptyState icon={<Users />} title={t('members.pick')} className="flex-1" />}
        </div>
      )}
    </div>
  )
}

function PersonDetail({ p, active }: { p: Person; active: boolean }) {
  const t = useT()
  const today = localDay()
  const week = useLatest('app.timeline', { from: localDay(1 - WEEK_DAYS), to: today, person: p.handle }, { active, scopes: ['tasks'] })

  const doing = p.open.filter((i) => i.status === 'in_progress').length
  const review = p.open.filter((i) => i.status === 'in_review').length
  const overdue = p.open.filter((i) => i.due && i.due <= today).length

  return (
    <ScrollArea className="min-w-0 flex-1">
      <div className="mx-auto flex w-full max-w-page-wide flex-col gap-5 px-6 py-5">
        <div className="flex items-center gap-3">
          <Avatar name={p.name} className="size-9 text-sub" />
          <div className="min-w-0">
            <div className="flex items-center gap-2 text-body font-semibold text-ink">
              {p.name}
              {p.me ? <Badge tone="outline">{t('members.me')}</Badge> : null}
            </div>
            <div className="text-meta tabular-nums text-ink2">@{p.handle}</div>
          </div>
        </div>

        <div className="flex flex-wrap gap-3">
          <Stat label={t('members.open')} value={p.open.length} tone="ink" />
          <Stat label={t('members.doing')} value={doing} tone="warn" />
          <Stat label={t('members.review')} value={review} tone="ok" />
          <Stat label={t('members.overdue')} value={overdue} tone={overdue ? 'danger' : 'idle'} />
        </div>

        <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-5">
          <Section title={t('members.open')} count={p.open.length}>
            <Card className="p-1">
              {p.open.length ? (
                p.open.map((it) => (
                  <ListRow
                    key={it.ref}
                    leading={<StatusIcon status={it.status} />}
                    title={it.title ?? it.ref}
                    subtitle={
                      <span className="inline-flex min-w-0 items-center gap-2">
                        <TaskMeta item={it} />
                      </span>
                    }
                    actions={<TaskMenu item={it} />}
                    onClick={() => go(taskRoute(it.ref))}
                  />
                ))
              ) : (
                <EmptyState compact title={t('members.open_empty')} />
              )}
            </Card>
          </Section>

          <div className="flex min-w-0 flex-col gap-5">
            <Section title={t('members.scrum')}>
              <ScrumEditor handle={p.handle} kind="morning" initial={p.scrum} empty={t('members.scrum_empty')} canRegen={p.me} testId="members-scrum" />
            </Section>

            <Section title={t('members.weekly')} actions={<span className="text-meta text-ink2">{t('members.weekly_desc')}</span>}>
              <Card className="px-3 pt-3 pb-1">
                {week.error ? (
                  <ErrorLine onRetry={week.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine>
                ) : !week.data ? (
                  <SkeletonList rows={4} />
                ) : !week.data.days.length ? (
                  <EmptyState compact title={t('members.weekly_empty')} />
                ) : (
                  week.data.days.map((d) => (
                    <div key={d.date}>
                      <div className="mb-1.5 text-meta font-semibold text-ink2">{shortDate(d.date)}</div>
                      <TimelineEntries entries={d.entries} />
                    </div>
                  ))
                )}
              </Card>
            </Section>
          </div>
        </div>
      </div>
    </ScrollArea>
  )
}
