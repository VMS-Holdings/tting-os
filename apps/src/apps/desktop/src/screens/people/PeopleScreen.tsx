// People: 그룹으로 묶은 명부 · 고른 사람(기본은 나)의 연결 날짜 축 · 열린 할 일 · 스크럼 · 이번 주 기록
import {
  Avatar,
  Badge,
  Button,
  Card,
  CountBadge,
  EmptyState,
  ErrorLine,
  Input,
  ListRow,
  PageHeader,
  ScrollArea,
  Section,
  Select,
  SidebarSection,
  SkeletonList,
  Stat,
} from '@tting-os/ui'
import { Users } from 'lucide-react'
import * as React from 'react'
import type { ConnectionsResult, Person } from '../../api-types'
import { localDay, shortDate, useT } from '../../i18n'
import { ConnectionRail } from '../../parts/connections'
import { connectionMarks, lastContacts } from '../../parts/connections-data'
import { ScrumEditor } from '../../parts/scrum'
import { StatusIcon, TaskMenu, TaskMeta } from '../../parts/task'
import { TimelineEntries } from '../../parts/timeline'
import { act, type Latest, useLatest } from '../../shell/data'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'

/** 이번 주 기록이 보이는 날 수 */
const WEEK_DAYS = 7
/** 연결 날짜 축: 지난 2주 · 앞으로 2주 */
const PAST_DAYS = 14
const AHEAD_DAYS = 14
const NO_GROUP = '\u0000none'
const NEW_GROUP = '\u0000new'

export default function PeopleScreen({ active }: ScreenProps) {
  const t = useT()
  const q = useLatest('app.people', {}, { active, scopes: ['tasks', 'people'] })
  const [from, to, today] = [localDay(-PAST_DAYS), localDay(AHEAD_DAYS), localDay()]
  const conn = useLatest('app.connections', { from, to }, { active, scopes: ['tasks', 'people'] })
  const people = q.data?.people ?? []
  const [pick, setPick] = React.useState<string | null>(null)
  const cur = people.find((p) => p.handle === pick) ?? people.find((p) => p.me) ?? people[0]
  const last = React.useMemo(() => lastContacts(conn.data?.items ?? [], today), [conn.data, today])
  const sections = React.useMemo(() => {
    const groups = [...(q.data?.groups ?? []), null]
    return groups
      .map((g) => ({ group: g, people: people.filter((p) => (p.group ?? null) === g) }))
      .filter((s) => s.people.length)
  }, [q.data, people])

  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader title={t('people.title')} description={t('people.description', { n: people.length })} />
      {q.error ? (
        <div className="px-6 py-4">
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
            {t('common.load_failed')}: {q.error}
          </ErrorLine>
        </div>
      ) : !q.data ? (
        <div className="px-6 py-4">
          <SkeletonList rows={5} />
        </div>
      ) : (
        <div className="flex min-h-0 flex-1">
          <nav aria-label={t('people.people')} className="w-pane-sm shrink-0 overflow-y-auto border-r border-line px-2 py-2">
            {sections.map((s) => (
              <SidebarSection key={s.group ?? NO_GROUP} title={s.group ?? t('people.group_none')}>
                {s.people.map((p) => {
                  const seen = last.get(p.handle)
                  return (
                    <ListRow
                      key={p.handle}
                      selected={cur?.handle === p.handle}
                      leading={<Avatar name={p.name} />}
                      title={p.name}
                      subtitle={seen ? `@${p.handle} · ${t('people.last_contact', { date: shortDate(seen) })}` : `@${p.handle}`}
                      meta={
                        <>
                          {p.me ? <Badge tone="outline">{t('people.me')}</Badge> : null}
                          <CountBadge n={p.open.length} />
                        </>
                      }
                      onClick={() => setPick(p.handle)}
                    />
                  )
                })}
              </SidebarSection>
            ))}
          </nav>
          {cur ? (
            <PersonDetail key={cur.handle} p={cur} people={people} groups={q.data.groups} conn={conn} range={{ from, to, today }} active={active} onPick={setPick} />
          ) : (
            <EmptyState icon={<Users />} title={t('people.pick')} className="flex-1" />
          )}
        </div>
      )}
    </div>
  )
}

function PersonDetail({
  p,
  people,
  groups,
  conn,
  range,
  active,
  onPick,
}: {
  p: Person
  people: Person[]
  groups: string[]
  conn: Latest<ConnectionsResult>
  range: { from: string; to: string; today: string }
  active: boolean
  onPick: (handle: string) => void
}) {
  const t = useT()
  const today = range.today
  const week = useLatest('app.timeline', { from: localDay(1 - WEEK_DAYS), to: today, person: p.handle }, { active, scopes: ['tasks'] })
  const names = React.useMemo(() => new Map(people.map((x) => [x.handle, x.name])), [people])

  const doing = p.open.filter((i) => i.status === 'in_progress').length
  const review = p.open.filter((i) => i.status === 'in_review').length
  const overdue = p.open.filter((i) => i.due && i.due <= today).length

  return (
    <ScrollArea className="min-w-0 flex-1">
      <div className="mx-auto flex w-full max-w-page-wide flex-col gap-5 px-6 py-5">
        <div className="flex items-center gap-3">
          <Avatar name={p.name} className="size-9 text-sub" />
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2 text-body font-semibold text-ink">
              {p.name}
              {p.me ? <Badge tone="outline">{t('people.me')}</Badge> : null}
            </div>
            <div className="text-meta tabular-nums text-ink2">@{p.handle}</div>
          </div>
          <GroupPicker p={p} groups={groups} />
        </div>

        <Section title={t('people.connections')} actions={<span className="text-meta text-ink2">{t('people.connections_desc')}</span>}>
          <Card className="px-3 pt-2 pb-2">
            {conn.error ? (
              <ErrorLine onRetry={conn.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine>
            ) : !conn.data ? (
              <SkeletonList rows={2} />
            ) : (
              <>
                <ConnectionRail
                  from={range.from}
                  to={range.to}
                  today={today}
                  items={conn.data.items}
                  focus={p.handle}
                  focusIsMe={p.me}
                  names={names}
                  onPick={onPick}
                />
                {!connectionMarks(conn.data.items, p.handle, p.me).size ? <p className="pt-1 text-meta text-ink2">{t('people.connections_empty')}</p> : null}
                {!conn.data.memory ? <p className="pt-1 text-meta text-ink2">{t('people.connections_memory_off')}</p> : null}
              </>
            )}
          </Card>
        </Section>

        <div className="flex flex-wrap gap-3">
          <Stat label={t('people.open')} value={p.open.length} tone="ink" />
          <Stat label={t('people.doing')} value={doing} tone="warn" />
          <Stat label={t('people.review')} value={review} tone="ok" />
          <Stat label={t('people.overdue')} value={overdue} tone={overdue ? 'danger' : 'idle'} />
        </div>

        <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-5">
          <Section title={t('people.open')} count={p.open.length}>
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
                <EmptyState compact title={t('people.open_empty')} />
              )}
            </Card>
          </Section>

          <div className="flex min-w-0 flex-col gap-5">
            <Section title={t('people.scrum')}>
              <ScrumEditor handle={p.handle} kind="morning" initial={p.scrum} empty={t('people.scrum_empty')} canRegen={p.me} testId="people-scrum" />
            </Section>

            <Section title={t('people.weekly')} actions={<span className="text-meta text-ink2">{t('people.weekly_desc')}</span>}>
              <Card className="px-3 pt-3 pb-1">
                {week.error ? (
                  <ErrorLine onRetry={week.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine>
                ) : !week.data ? (
                  <SkeletonList rows={4} />
                ) : !week.data.days.length ? (
                  <EmptyState compact title={t('people.weekly_empty')} />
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

/** 그룹 고르기. 「새 그룹…」을 고르면 이름 칸으로 바뀐다 */
function GroupPicker({ p, groups }: { p: Person; groups: string[] }) {
  const t = useT()
  const [adding, setAdding] = React.useState(false)
  const [name, setName] = React.useState('')
  const save = (group: string | null) => void act('app.person_group', { handle: p.handle, group })
  if (adding)
    return (
      <form
        className="flex w-field shrink-0 items-center gap-1.5"
        onSubmit={(e) => {
          e.preventDefault()
          if (name.trim()) save(name.trim())
          setAdding(false)
          setName('')
        }}
      >
        <Input
          size="sm"
          autoFocus
          aria-label={t('people.group_new_placeholder')}
          placeholder={t('people.group_new_placeholder')}
          value={name}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape') setAdding(false)
          }}
        />
        <Button size="sm" type="submit" disabled={!name.trim()}>
          {t('people.group_save')}
        </Button>
      </form>
    )
  return (
    <div className="w-field-sm shrink-0">
    <Select
      size="sm"
      aria-label={t('people.group')}
      value={p.group ?? NO_GROUP}
      onValueChange={(v) => (v === NEW_GROUP ? setAdding(true) : save(v === NO_GROUP ? null : v))}
      groups={[
        { label: t('people.group'), options: groups.map((g) => ({ value: g, label: g })) },
        {
          options: [
            { value: NO_GROUP, label: p.group ? t('people.group_clear') : t('people.group_none') },
            { value: NEW_GROUP, label: t('people.group_new') },
          ],
        },
      ]}
    />
    </div>
  )
}
