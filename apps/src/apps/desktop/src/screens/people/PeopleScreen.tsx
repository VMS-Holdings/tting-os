// People: 사람마다 한 줄인 타임라인(나 · 그룹별) · 고른 사람(기본은 나)의 열린 할 일 · 스크럼 · 이번 주 기록
import {
  Avatar,
  Badge,
  Button,
  Card,
  EmptyState,
  ErrorLine,
  IconButton,
  Input,
  ListRow,
  ScrollArea,
  Section,
  Select,
  SkeletonList,
  Stat,
} from '@tting-os/ui'
import { Pencil, Users } from 'lucide-react'
import * as React from 'react'
import { Screen } from '../../parts/screen'
import { type Connection, PERSON_ID_FIELDS, type Person, type PersonIdField } from '../../api-types'
import { localDay, shortDate, useT } from '../../i18n'
import { type LaneGroup, PeopleTimeline } from '../../parts/connections'
import { lastContacts } from '../../parts/connections-data'
import { ScrumEditor } from '../../parts/scrum'
import { useTargetRow } from '../../parts/target-row'
import { StatusIcon, TaskMenu, TaskMeta } from '../../parts/task'
import { isOverdue } from '../../parts/due'
import { TimelineEntries } from '../../parts/timeline'
import { act, useLatest } from '../../shell/data'
import { CONNECTIONS, go, type ScreenProps, taskRoute } from '../../shell/nav'
import { ID_HINTS, ID_LABELS, idChanged, idValue } from './ids'

/** 이번 주 기록이 보이는 날 수 */
const WEEK_DAYS = 7
/** 연결 날짜 축: 지난 2주 · 앞으로 2주 */
const PAST_DAYS = 14
const AHEAD_DAYS = 14
const EMPTY: Connection[] = []
const NO_GROUP = '\u0000none'
const NEW_GROUP = '\u0000new'

export default function PeopleScreen({ route, active }: ScreenProps) {
  const t = useT()
  const q = useLatest('app.people', {}, { active, scopes: ['tasks', 'people'] })
  const [from, to, today] = [localDay(-PAST_DAYS), localDay(AHEAD_DAYS), localDay()]
  const conn = useLatest('app.connections', { from, to }, { active, scopes: ['tasks', 'people'] })
  const people = q.data?.people ?? []
  const [pick, setPick] = React.useState<string | null>(null)
  // ⌘K 의 사람 결과(`#/people?key=<handle>`)로 오면 그 사람을 고른다
  React.useEffect(() => {
    if (route.key) setPick(route.key)
  }, [route.key])
  useTargetRow(route.key, !!q.data && !!conn.data, 'start')
  const choose = (handle: string) => {
    setPick(handle)
    if (route.key) go({ screen: 'people' })
  }
  const cur = people.find((p) => p.handle === pick) ?? people.find((p) => p.me) ?? people[0]
  const items = conn.data?.items ?? EMPTY
  const names = React.useMemo(() => new Map(people.map((x) => [x.handle, x.name])), [people])
  const groups = React.useMemo((): LaneGroup[] => {
    const last = lastContacts(items, today)
    const lane = (p: Person) => ({ handle: p.handle, name: p.name, me: p.me, last: last.get(p.handle) })
    const others = people.filter((p) => !p.me)
    const named = [...(q.data?.groups ?? []), null].map((g) => ({
      title: g ?? t('people.group_none'),
      lanes: others.filter((p) => (p.group ?? null) === g).map(lane),
    }))
    return [{ title: null, lanes: people.filter((p) => p.me).map(lane) }, ...named].filter((g) => g.lanes.length)
  }, [q.data, people, items, today, t])

  return (
    <Screen head="new" title={t('people.title')} description={t('people.description', { n: people.length })}>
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
      ) : !people.length ? (
        <EmptyState
          icon={<Users />}
          title={t('people.empty')}
          description={t('people.empty_hint')}
          className="flex-1"
          action={
            <Button variant="primary" onClick={() => go(CONNECTIONS)}>
              {t('people.open_connections')}
            </Button>
          }
        />
      ) : (
        <ScrollArea className="min-h-0 flex-1">
          <div className="mx-auto flex w-full max-w-page-full flex-col gap-5 px-6 py-5">
            <Section title={t('people.connections')} actions={<span className="text-meta text-ink2">{t('people.connections_desc')}</span>}>
              <Card className="overflow-hidden">
                {conn.error ? (
                  <div className="p-3">
                    <ErrorLine onRetry={conn.reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine>
                  </div>
                ) : !conn.data ? (
                  <div className="p-3">
                    <SkeletonList rows={4} />
                  </div>
                ) : (
                  <>
                    <PeopleTimeline from={from} to={to} today={today} items={items} groups={groups} names={names} selected={cur?.handle ?? null} onPick={choose} />
                    {!items.length ? <p className="px-3 pb-2 text-meta text-ink2">{t('people.connections_empty')}</p> : null}
                    {!conn.data.memory ? <p className="px-3 pb-2 text-meta text-ink2">{t('people.connections_memory_off')}</p> : null}
                  </>
                )}
              </Card>
            </Section>
            {cur ? <PersonDetail key={cur.handle} p={cur} groups={q.data.groups} today={today} active={active} /> : null}
          </div>
        </ScrollArea>
      )}
    </Screen>
  )
}

function PersonDetail({ p, groups, today, active }: { p: Person; groups: string[]; today: string; active: boolean }) {
  const t = useT()
  const week = useLatest('app.timeline', { from: localDay(1 - WEEK_DAYS), to: today, person: p.handle }, { active, scopes: ['tasks'] })

  const doing = p.open.filter((i) => i.status === 'in_progress').length
  const review = p.open.filter((i) => i.status === 'in_review').length
  const overdue = p.open.filter((i) => isOverdue(i, today)).length

  return (
    <div className="flex flex-col gap-5" data-row={p.handle}>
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

      <div className="flex flex-wrap gap-3">
        <Stat label={t('people.open')} value={p.open.length} tone="ink" />
        <Stat label={t('people.doing')} value={doing} tone="warn" />
        <Stat label={t('people.review')} value={review} tone="ok" />
        <Stat label={t('people.overdue')} value={overdue} tone={overdue ? 'danger' : 'idle'} />
      </div>

      <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-5">
        <div className="flex min-w-0 flex-col gap-5">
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

          <Section title={t('people.ids')} actions={<span className="text-meta text-ink2">{t('people.ids_desc')}</span>}>
            <Card className="p-1">
              {PERSON_ID_FIELDS.map((f) => (
                <IdRow key={f} p={p} field={f} />
              ))}
            </Card>
          </Section>
        </div>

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
  )
}

function IdRow({ p, field }: { p: Person; field: PersonIdField }) {
  const t = useT()
  const cur = p.ids?.[field] ?? null
  const [draft, setDraft] = React.useState<string | null>(null)
  const label = t(ID_LABELS[field])
  const name = <span className="w-24 shrink-0 truncate text-sub text-ink2">{label}</span>
  if (draft !== null)
    return (
      <form
        className="flex min-h-10 items-center gap-3 px-3 py-1.5"
        onSubmit={(e) => {
          e.preventDefault()
          if (idChanged(cur, draft)) void act('app.person_id', { handle: p.handle, field, value: idValue(draft) })
          setDraft(null)
        }}
      >
        {name}
        <Input
          size="sm"
          autoFocus
          aria-label={label}
          placeholder={t(ID_HINTS[field])}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape') setDraft(null)
          }}
        />
        <Button size="sm" type="submit">
          {t('common.save')}
        </Button>
      </form>
    )
  return (
    <ListRow
      leading={name}
      title={cur ?? <span className="text-ink2">{t('people.id_unset')}</span>}
      actions={
        <IconButton size="sm" label={t('people.id_edit', { field: label })} onClick={() => setDraft(cur ?? '')}>
          <Pencil />
        </IconButton>
      }
      onClick={() => setDraft(cur ?? '')}
    />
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
