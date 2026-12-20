// 오늘: 왼쪽 「내 차례」 · 오늘 할 일 · 확인할 지식, 오른쪽 일정 · 기다리는 중 · 스크럼. 새 할 일은 셸이 아래에 띄운 입력으로 적는다.
// 처음 켰을 때는 「시작하기」 네 단계가 먼저 보인다. 보드는 할 일 탭에만 있다.
import { Button, Card, EmptyState, ErrorLine, IconButton, ListRow, ScrollArea, Section, Segmented, SkeletonList, cn } from '@tting-task-manager/ui'
import { RefreshCw } from 'lucide-react'
import * as React from 'react'
import { openUrl } from '../../api'
import type { Agenda, AgendaItem, Item, TurnItem } from '../../api-types'
import { getLang, hhmm, t as tt, useT } from '../../i18n'
import { changesLive, type LiveKinds, useLiveKinds } from '../../parts/live'
import { TaskScreen } from '../../parts/screen'
import { ScrumEditor } from '../../parts/scrum'
import { sourceName, TaskRow } from '../../parts/task'
import { shellAction } from '../../shell/actions'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { CONNECTIONS, go, type ScreenProps } from '../../shell/nav'
import { pushUndoRef } from '../../shell/undo'
import { CheckSection } from './Checks'
import { GettingStarted } from './GettingStarted'
import { MyTurnSection } from './MyTurn'
import { agendaDetail, isPast, openTurns, toCheck } from './today'

const POLL_MS = 30_000
const AGENDA_POLL_MS = 5 * 60_000
/** 「내 차례」가 바뀌는 `changed` 범위 */
const TURN_SCOPES = ['tasks', 'runs', 'outputs', 'accounts', 'notices']

/** 기다린 동안: `15시간째` */
function since(iso: string | null): string {
  if (!iso) return ''
  const m = Math.max(0, Math.round((Date.now() - new Date(iso).getTime()) / 60_000))
  return m < 60 ? tt('shell.live_for_minutes', { n: m }) : tt('shell.live_for_hours', { n: Math.round(m / 60) })
}

export default function TodayScreen({ active }: ScreenProps) {
  const t = useT()
  const today = useLatest('app.today', {}, { active, scopes: ['tasks', 'scrum'] })
  const turn = useLatest('app.my_turn', {}, { active, scopes: TURN_SCOPES, pollMs: POLL_MS })
  const live = useLiveKinds(active)
  const pending = useLatest('knowledge.pending', {}, { active, scopes: ['knowledge'] })
  const agenda = useLatest('app.agenda', {}, { active, scopes: ['accounts'], pollMs: AGENDA_POLL_MS })
  const setup = useLatest('app.setup', {}, { active, scopes: ['tasks', 'accounts', 'projects', 'agents', 'settings'] })
  useServerEvent((e) => {
    if (changesLive(e)) turn.reload()
  })
  const [dismissed, setDismissed] = React.useState<string[]>([])
  const checkRef = React.useRef<HTMLDivElement>(null)

  const reload = () => {
    for (const q of [today, turn, pending, agenda, setup]) q.reload()
  }
  const finish = async (i: TurnItem) => {
    if (!i.task || (await act('app.finish', { ref: i.task })) === undefined) return
    pushUndoRef(t('today.finished'), i.task)
    turn.reload()
    today.reload()
  }
  const closeSetup = async () => {
    if ((await act('app.setup_close', {})) !== undefined) setup.reload()
  }

  const d = today.data
  const check = toCheck(pending.data)
  const starting = setup.data?.show ? setup.data : null
  // 처음 켠 채 할 일이 아직 없으면 빈 묶음들을 늘어놓지 않는다. 처음 켰는지 알기 전에도 그리지 않는다
  const bare = starting ? !starting.steps.task : !setup.data && !setup.error
  const dateLabel = new Date().toLocaleDateString(getLang(), { month: 'long', day: 'numeric', weekday: 'long' })

  return (
    <TaskScreen
      title={dateLabel}
      actions={
        <IconButton label={t('common.refresh')} onClick={reload}>
          <RefreshCw />
        </IconButton>
      }
    >
      <ScrollArea className="flex-1">
        <div className="flex flex-col gap-5 px-screen-x pt-4 pb-float-clear">
          {today.error || turn.error ? <ErrorLine onRetry={reload} retryLabel={t('common.retry')}>{t('common.load_failed')}</ErrorLine> : null}
          {starting ? <GettingStarted state={starting} onClose={() => void closeSetup()} /> : null}
          {bare ? null : (
            <div className="grid grid-cols-11 gap-5">
              <div className="col-span-7 flex min-w-0 flex-col gap-5">
                <MyTurnSection
                  items={turn.data ? openTurns(turn.data.items, dismissed) : turn.error ? [] : undefined}
                  knowledge={
                    check.entries.length
                      ? { total: check.entries.length, candidates: check.candidates, conflicts: check.conflicts, onShow: () => checkRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' }) }
                      : null
                  }
                  onFinish={(i) => void finish(i)}
                  onDismiss={(i) => setDismissed((x) => [...x, i.subject])}
                  onDecided={reload}
                />
                <TodoSection items={d?.todo.items ?? (today.error ? [] : undefined)} total={d?.todo.total ?? 0} live={live} />
                {check.entries.length || check.stale.count ? (
                  <div ref={checkRef} className="min-w-0 scroll-mt-4">
                    <CheckSection entries={check.entries} stale={check.stale} reload={pending.reload} />
                  </div>
                ) : null}
              </div>
              <div className="col-span-4 flex min-w-0 flex-col gap-5">
                <AgendaSection data={agenda.data} failed={!!agenda.error} />
                <WaitingSection items={d?.waiting ?? (today.error ? [] : undefined)} live={live} />
                <ScrumSection initial={d?.scrum} />
              </div>
            </div>
          )}
        </div>
      </ScrollArea>
    </TaskScreen>
  )
}

/** 오늘 할 일: 기한이 오늘이거나 지난 것, 진행 중, 그다음 우선순위 순 (서버가 줄여 준다) */
function TodoSection({ items, total, live }: { items: Item[] | undefined; total: number; live: LiveKinds }) {
  const t = useT()
  return (
    <Section title={t('today.todo')} count={items ? total : undefined}>
      <Card className="p-1" data-tour="today-todo" data-testid="today-todo">
        {!items ? <SkeletonList rows={4} className="p-2" /> : null}
        {items && !items.length ? (
          <EmptyState
            compact
            title={t('today.todo_empty')}
            description={t('today.todo_empty_hint')}
            action={
              <Button size="sm" onClick={() => shellAction('new_task')}>
                {t('today.todo_write')}
              </Button>
            }
          />
        ) : null}
        {items?.map((it) => <TaskRow key={it.ref} item={it} live={live.get(it.ref)} />)}
        {items && total > items.length ? (
          <Button size="sm" variant="ghost" className="w-full justify-start" onClick={() => go({ screen: 'tasks' })} data-testid="today-todo-all">
            {t('today.todo_all', { n: total })}
          </Button>
        ) : null}
      </Card>
    </Section>
  )
}

function AgendaSection({ data, failed }: { data: Agenda | undefined; failed: boolean }) {
  const t = useT()
  const when = (e: AgendaItem) => (e.all_day ? t('today.agenda_all_day') : hhmm(e.start))
  return (
    <Section title={t('today.agenda')}>
      <Card className="p-1" data-testid="today-agenda">
        {!data ? failed ? <EmptyState compact title={t('today.agenda_offline')} /> : <SkeletonList rows={3} className="p-2" /> : null}
        {data && !data.items.length ? (
          data.connected ? (
            <EmptyState compact title={data.memory ? t('today.agenda_empty') : t('today.agenda_offline')} />
          ) : (
            <EmptyState
              compact
              title={t('today.agenda_connect_hint')}
              action={
                <Button size="sm" onClick={() => go(CONNECTIONS)}>
                  {t('today.agenda_connect')}
                </Button>
              }
            />
          )
        ) : null}
        {data?.items.map((e, i) => (
          <ListRow
            key={`${e.start}:${e.title ?? ''}:${i}`}
            interactive={!!e.url}
            leading={<time className={cn('w-10 text-meta tabular-nums', isPast(e) ? 'text-ink2' : 'text-ink')}>{when(e)}</time>}
            title={<span className={cn(isPast(e) && 'text-ink2')}>{e.title ?? t('today.agenda_untitled')}</span>}
            subtitle={agendaDetail(e) || undefined}
            onClick={e.url ? () => void openUrl(e.url!) : undefined}
          />
        ))}
      </Card>
    </Section>
  )
}

/** 무엇을 기다리는지. 적어 둔 것이 없으면 그 일이 온 곳 */
function waitingFor(w: Item): string | null {
  if (typeof w.meta.waiting_for === 'string') return w.meta.waiting_for
  return w.source === 'app' || w.source === 'manual' ? null : sourceName(w.source)
}

function WaitingSection({ items, live }: { items: Item[] | undefined; live: LiveKinds }) {
  const t = useT()
  return (
    <Section title={t('today.waiting')} count={items?.length}>
      <Card className="p-1" data-testid="today-waiting">
        {items && items.length === 0 ? <EmptyState compact title={t('today.waiting_empty')} /> : null}
        {items?.map((w) => (
          <TaskRow key={w.ref} size="sm" item={w} live={live.get(w.ref)} note={[waitingFor(w), since(w.updated_at)].filter(Boolean).join(' · ')} />
        ))}
      </Card>
    </Section>
  )
}

function ScrumSection({ initial }: { initial?: { morning: string | null; evening: string | null } }) {
  const t = useT()
  const [kind, setKind] = React.useState<'morning' | 'evening'>('morning')
  return (
    <Section
      title={t('today.scrum')}
      actions={
        <Segmented
          aria-label={t('today.scrum')}
          value={kind}
          onChange={setKind}
          options={[
            { value: 'morning', label: t('today.morning') },
            { value: 'evening', label: t('today.evening') },
          ]}
        />
      }
    >
      <ScrumEditor key={kind} kind={kind} initial={initial?.[kind]} empty={t('today.scrum_empty')} canRegen testId="today-scrum" />
    </Section>
  )
}
