// 작업 현황: 돌려 둔 일을 급한 순으로 모은다. 왼쪽에서 고르면 그 대화가 오른쪽에 열려, 화면을 떠나지 않고 승인하고 답한다
import { Button, Dot, EmptyState, ErrorLine, ListRow, ResizeHandle, ScrollArea, Section, SkeletonList, Spinner, Split, SplitPanel, type Tone } from '@tting-task-manager/ui'
import { ArrowUpRight, ListChecks } from 'lucide-react'
import * as React from 'react'
import type { LiveGroup, LiveItem } from '../../api-types'
import { localDay, type MsgKey, shortDate, useT } from '../../i18n'
import { changesLive, useLive, useLiveKinds } from '../../parts/live'
import { Screen } from '../../parts/screen'
import { TurnActions, useOpenTurn } from '../../parts/turn'
import { StateBadge, useOpenWork, WORK_SCOPES, workDetail, workNow, workTitle } from '../../parts/work'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { chatRoute, fromTarget, go, outputRoute, type ScreenProps } from '../../shell/nav'
import { ChatBox } from '../rooms/ChatBox'
import { RunBench } from '../rooms/RunBench'
import { NO_OUTPUTS, NO_RUNS, TaskChat, useTaskRoom } from '../rooms/TaskChat'
import { dayBefore, keyed, seenByDay } from './work-list'

const POLL_MS = 30_000
/** 왼쪽 목록 폭 (px): 처음 · 가장 좁게 · 가장 넓게 */
const LIST_WIDTH = 440
const LIST_MIN = 320
const LIST_MAX = 720

const GROUPS: { id: Exclude<LiveGroup, 'seen'>; title: MsgKey }[] = [
  { id: 'mine', title: 'shell.work_mine' },
  { id: 'broken', title: 'shell.work_broken' },
  { id: 'done', title: 'shell.work_done' },
  { id: 'working', title: 'shell.work_working' },
]
const TONE: Record<LiveGroup, Tone> = { mine: 'accent', broken: 'danger', done: 'ok', working: 'warn', seen: 'idle' }

export default function WorkScreen({ active }: ScreenProps) {
  const t = useT()
  const [since, setSince] = React.useState(() => localDay())
  const live = useLatest('app.live', { since }, { active, pollMs: POLL_MS, scopes: WORK_SCOPES })
  useServerEvent((e) => (changesLive(e) || e.kind === 'market_run') && live.reload())
  const work = useOpenWork(live.data?.items)
  const items = React.useMemo(() => keyed(work), [work])
  const turn = useOpenTurn(live.reload)
  const [picked, setPicked] = React.useState<{ key: string; item: LiveItem } | null>(null)
  // 고른 일은 목록에서 빠져도(끝냄 · 받아들임) 오른쪽에 그대로 둔다
  const current = picked && (items.find((x) => x.key === picked.key) ?? picked)
  const [showSeen, setShowSeen] = React.useState(false)
  const list = React.useRef<HTMLDivElement>(null)
  React.useEffect(() => {
    if (active) list.current?.focus({ preventScroll: true })
  }, [active])

  const check = async (i: LiveItem) => {
    if (i.job) await act('jobs.seen', { id: i.job })
    else if (i.run) await act('runs.seen', { run: i.run })
    else if (i.session) await act('chat.seen', { session: i.session })
    live.reload()
  }
  const pick = (key: string, item: LiveItem) => {
    // 할 일 방이 있는 것만 오른쪽에 열린다
    if (item.turn && !fromTarget(item.route)?.task) return turn.open(item.turn)
    if (item.knowledge) return go({ screen: 'today' })
    setPicked({ key, item })
    // 대화와 Run 은 오른쪽에 보이면서 스스로 본 것이 된다
    if (item.job && item.group !== 'seen') void check(item)
  }
  const again = async (i: LiveItem) => {
    if (i.run) await act('runs.restart', { run: i.run })
    else if (i.session) await act('chat.resume', { session: i.session })
    live.reload()
  }
  const rowEls = () => [...(list.current?.querySelectorAll<HTMLElement>('[data-work]') ?? [])]
  /** 초점이 있던 줄. 그 줄이 다른 묶음으로 가며 사라지면 그 자리의 줄이 초점을 받는다 */
  const at = React.useRef(-1)
  React.useLayoutEffect(() => {
    if (!active || at.current < 0 || document.activeElement !== document.body) return
    const rows = rowEls()
    ;(rows[Math.min(at.current, rows.length - 1)] ?? list.current)?.focus({ preventScroll: true })
  }, [items, active])
  const move = (e: React.KeyboardEvent) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    const rows = rowEls()
    const at = rows.indexOf(document.activeElement as HTMLElement)
    const next = rows[e.key === 'ArrowDown' ? at + 1 : Math.max(0, at - 1)]
    if (!next) return
    e.preventDefault()
    next.focus()
  }

  const rowsOf = (group: { key: string; item: LiveItem }[]) =>
    group.map(({ key, item: i }) => {
      const line = workNow(i)
      return (
        <ListRow
          key={key}
          data-work={i.group}
          selected={current?.key === key}
          leading={i.group === 'working' ? <Spinner className="size-3 border-input border-t-warn" label={t('tasks.live_working')} /> : <Dot tone={TONE[i.group]} />}
          title={workTitle(i)}
          subtitle={
            <>
              <span className="block truncate">{workDetail(i)}</span>
              {line ? <span className="block truncate text-ink">{line}</span> : null}
            </>
          }
          meta={<StateBadge state={i.state} />}
          actions={<Actions item={i} onPick={() => pick(key, i)} onAgain={() => void again(i)} onCheck={() => void check(i)} onDone={live.reload} />}
          onClick={() => pick(key, i)}
        />
      )
    })
  const seen = seenByDay(items.filter((x) => x.item.group === 'seen'))
  const n = items.length
  return (
    <Screen title={t('shell.work_title')} description={live.data ? (since === localDay() ? t('shell.work_today', { n }) : t('shell.work_since', { n, date: shortDate(since) })) : undefined}>
      <Split orientation="horizontal" className="flex-1" storageKey="work">
        <SplitPanel id="list" defaultSize={LIST_WIDTH} minSize={LIST_MIN} maxSize={LIST_MAX} groupResizeBehavior="preserve-pixel-size">
          <div className="flex h-full min-h-0 flex-col">
            <ScrollArea className="flex-1">
              <div ref={list} tabIndex={-1} onKeyDown={move} onFocus={(e) => (at.current = rowEls().findIndex((r) => r.contains(e.target)))} onBlur={(e) => e.relatedTarget && (at.current = -1)} className="flex flex-col gap-3 px-2 py-2 outline-none" data-testid="work-list">
                {live.error ? (
                  <ErrorLine className="px-2" onRetry={live.reload} retryLabel={t('common.retry')}>
                    {live.error}
                  </ErrorLine>
                ) : null}
                {!live.data && !live.error ? <SkeletonList rows={6} /> : null}
                {live.data && !n ? <EmptyState compact icon={<ListChecks />} title={t('shell.live_empty')} /> : null}
                {GROUPS.map((g) => {
                  const group = items.filter((x) => x.item.group === g.id)
                  return group.length ? (
                    <Section key={g.id} title={t(g.title)} count={group.length} className="[&>div:first-child]:px-3" bodyClassName="flex flex-col gap-px">
                      {rowsOf(group)}
                    </Section>
                  ) : null
                })}
                {seen.map(({ day, rows }) => {
                  const today = day === localDay()
                  return (
                    <Section
                      key={day}
                      title={today ? t('shell.work_seen') : shortDate(day)}
                      count={rows.length}
                      open={!today || showSeen}
                      onToggle={today ? () => setShowSeen(!showSeen) : undefined}
                      className="[&>div:first-child]:px-3"
                      bodyClassName="flex flex-col gap-px"
                    >
                      {rowsOf(rows)}
                    </Section>
                  )
                })}
                {live.data ? (
                  <Button size="sm" variant="ghost" className="self-start" onClick={() => setSince(dayBefore(since))} data-testid="work-earlier">
                    {t('shell.work_earlier')}
                  </Button>
                ) : null}
              </div>
            </ScrollArea>
            <div className="flex shrink-0 gap-3 border-t border-line px-4 py-2 text-min text-ink2">
              <span className="shrink-0">{t('shell.work_keys')}</span>
              <span className="truncate">{t('shell.work_keys_seen')}</span>
            </div>
          </div>
        </SplitPanel>
        <ResizeHandle label={t('chat.resize')} />
        <SplitPanel id="detail" minSize={360}>
          {current ? <Detail key={current.key} item={current.item} active={active} /> : <EmptyState className="h-full" icon={<ListChecks />} title={t('shell.work_pick')} />}
        </SplitPanel>
      </Split>
      {turn.dialog}
    </Screen>
  )
}

/** 줄 끝의 단추. 승인은 여기서 하지 않는다: 오른쪽 카드를 읽고 한다 */
function Actions({ item, onPick, onAgain, onCheck, onDone }: { item: LiveItem; onPick: () => void; onAgain: () => void; onCheck: () => void; onDone: () => void }) {
  const t = useT()
  const button = (label: MsgKey, onClick: () => void) => (
    <Button size="sm" onClick={onClick}>
      {t(label)}
    </Button>
  )
  const checked = (
    <Button size="sm" variant="link" className="ml-1.5" onClick={onCheck}>
      {t('shell.work_checked')}
    </Button>
  )
  if (item.turn) return <TurnActions item={item.turn} onOpen={onPick} onDone={onDone} />
  if (item.knowledge) return button('today.turn_check_show', onPick)
  if (item.group === 'mine') return button(item.state === 'approval' ? 'shell.work_read' : item.state === 'question' ? 'shell.work_answer' : 'shell.work_result', onPick)
  if (item.state === 'interrupted') return button('chat.cut_again', onAgain)
  if (item.group === 'broken')
    return (
      <>
        {item.run ? button('chat.restart', onAgain) : null}
        {checked}
      </>
    )
  if (item.group === 'done')
    return (
      <>
        {button('shell.work_result', onPick)}
        {checked}
      </>
    )
  return null
}

function Detail({ item, active }: { item: LiveItem; active: boolean }) {
  const t = useT()
  const route = fromTarget(item.route)
  const open = route ? (
    <Button size="sm" variant="ghost" onClick={() => go(route)} data-testid="work-open">
      <ArrowUpRight />
      {t('shell.work_open')}
    </Button>
  ) : null
  if (route?.task) return <TaskSide task={route.task} run={item.run} active={active} tools={open} />
  if (route?.screen === 'chats' && item.session) return <ChatSide id={item.session} active={active} tools={open} />
  return <EmptyState className="h-full" icon={<ListChecks />} title={workTitle(item)} description={item.group === 'working' ? t('shell.work_elsewhere') : (item.now ?? t('shell.work_elsewhere'))} action={open} />
}

function TaskSide({ task, run, active, tools }: { task: string; run: string | null; active: boolean; tools: React.ReactNode }) {
  const { detail, runs, outputs } = useTaskRoom(task, active)
  const { waits } = useLive(active)
  const [at, setAt] = React.useState(run)
  const list = runs.data?.items ?? NO_RUNS
  const items = outputs.data?.items ?? NO_OUTPUTS
  const current = at ? list.find((r) => r.id === at) : undefined
  if (at && !runs.data) return <SkeletonList className="p-4" rows={6} />
  if (current) return <RunBench key={current.id} taskRef={task} runs={list} run={current} outputs={items} active={active} reload={runs.reload} tools={tools} onRun={setAt} outputsOpen />
  return <TaskChat taskRef={task} detail={detail} waits={waits.has(task)} outputs={items} active={active} seen={active} compact onOutput={(id) => go(outputRoute(task, id))} tools={tools} />
}

const FULL = { rect: { x: 0, y: 0, w: 0, h: 0 }, many: true, selected: true, shown: true, grip: () => ({}) }

function ChatSide({ id, active, tools }: { id: string; active: boolean; tools: React.ReactNode }) {
  const rooms = useLatest('chat.rooms', { kind: 'free' }, { active, scopes: ['chat'] })
  const topics = useLatest('chat.topics', {}, { active, scopes: ['chat'] })
  const live = useLiveKinds(active)
  const visit = (session: string) => go(chatRoute(session))
  return (
    <ChatBox
      id={id}
      rooms={rooms.data?.items}
      topics={topics.data?.items ?? []}
      live={live}
      models={undefined}
      active={active}
      pane={FULL}
      focus={false}
      isOpen={() => false}
      onOpen={visit}
      onFile={() => visit(id)}
      onNewChat={() => {}}
      onWrite={() => {}}
      onClose={() => {}}
      onChanged={rooms.reload}
      tools={tools}
    />
  )
}
