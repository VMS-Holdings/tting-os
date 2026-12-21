// 대화 탭(할 일 방): 왼쪽 방 목록, 오른쪽 할 일 작업대. 일반 대화는 ChatsScreen
import { Button, cn, EmptyState, ErrorLine, ListRow, ResizeHandle, ScrollArea, Section, SkeletonList, Split, SplitPanel } from '@tting-task-manager/ui'
import { Maximize2, MessagesSquare, Minimize2, Plus } from 'lucide-react'
import * as React from 'react'
import type { Run, Session } from '../../api-types'
import { dayTime, hhmm, localDay, shortDate, useT } from '../../i18n'
import { type LiveKinds, useLive, withoutOpen } from '../../parts/live'
import type { Waits } from '../../parts/shown-status'
import { modelLabel } from '../../parts/models'
import { setWide, useWide } from '../../parts/preview/wide'
import { TaskScreen } from '../../parts/screen'
import { statusLabel, TaskRow } from '../../parts/task'
import { shellAction } from '../../shell/actions'
import { useLatest, useServerEvent } from '../../shell/data'
import { useRoomChoices } from '../../shell/float'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'
import { TURN_EVENTS } from './ChatBox'
import { type Room, type RoomGroup, roomGroups, roomList } from './room-list'
import { useChatHidden } from './task-chat-hidden'
import { TaskBench } from './TaskBench'

/** 「보낼 곳」 메뉴에 보일 방의 수 */
const CHOICES = 8
/** 왼쪽 방 목록 폭 (px): 처음 · 가장 좁게 · 가장 넓게 */
const LIST_WIDTH = 264
const LIST_MIN = 200
const LIST_MAX = 640

export default function RoomsScreen({ route, active }: ScreenProps) {
  const t = useT()
  const wide = useWide()
  const rooms = useLatest('chat.rooms', { kind: 'task' }, { active, scopes: ['chat', 'tasks'] })
  const runs = useLatest('runs.list', { limit: 200 }, { active, scopes: ['tasks'] })
  useServerEvent((e) => {
    if (e.kind === 'run') runs.reload()
    if (e.kind === 'chat' && TURN_EVENTS.has(e.data.type)) rooms.reload()
  })
  const { kinds, waits } = useLive(active)
  // 대화를 숨긴 방의 답은 보고 있는 것이 아니다
  const open = useChatHidden(route.task) ? undefined : route.task
  const live = React.useMemo(() => withoutOpen(kinds, [open]), [kinds, open])
  const none = rooms.data && !rooms.data.items.length
  const [opened, setOpened] = React.useState(false)

  // 크게: 칸을 갈아 끼우면 작업대가 다시 만들어져 열린 결과물이 닫힌다 — 감추기만 한다
  const folded = wide && !!route.task
  return (
    <TaskScreen
      title={t('shell.view_chatting')}
      description={rooms.data ? t('chat.rooms_count', { n: rooms.data.items.length }) : undefined}
      lead={
        route.task && opened ? (
          <Button size="sm" aria-pressed={wide} onClick={() => setWide(!wide)} data-testid="pane-solo">
            {wide ? <Minimize2 /> : <Maximize2 />}
            {t(wide ? 'chat.pane_all' : 'chat.pane_solo')}
          </Button>
        ) : undefined
      }
    >
      <Split orientation="horizontal" className="flex-1" storageKey="rooms-list">
        <SplitPanel id="list" hidden={folded} defaultSize={LIST_WIDTH} minSize={LIST_MIN} maxSize={LIST_MAX} groupResizeBehavior="preserve-pixel-size">
          <RoomList rooms={rooms.data?.items} runs={runs.data?.items} live={live} waits={waits} active={active} error={rooms.error} reload={rooms.reload} route={route} />
        </SplitPanel>
        <ResizeHandle label={t('chat.resize')} hidden={folded} />
        <SplitPanel id="main" minSize={360}>
          {route.task ? (
            <TaskBench key={route.task} taskRef={route.task} live={live.get(route.task)} waits={waits.has(route.task)} runId={route.run} out={route.out} seq={route.seq} active={active} onPanes={setOpened} />
          ) : none ? (
            <div data-testid="rooms-none" className="h-full">
              <EmptyState
                className="h-full"
                icon={<MessagesSquare />}
                title={t('chat.no_rooms')}
                description={t('chat.no_rooms_desc')}
                action={
                  <Button variant="primary" onClick={() => shellAction('new_task')}>
                    <Plus />
                    {t('tasks.first_task')}
                  </Button>
                }
              />
            </div>
          ) : (
            // 할 일 방을 고르지 않았으면 아래 입력은 새 할 일이다
            <EmptyState className="h-full" icon={<MessagesSquare />} title={t('shell.new_task')} description={t('chat.new_task_hint')} />
          )}
        </SplitPanel>
      </Split>
    </TaskScreen>
  )
}

function RoomList({
  rooms: sessions,
  runs,
  live,
  waits,
  active,
  error,
  reload,
  route,
}: {
  rooms: Session[] | undefined
  runs: Run[] | undefined
  live: LiveKinds
  waits: Waits
  active: boolean
  error: string | null
  reload: () => void
  route: ScreenProps['route']
}) {
  const t = useT()
  const ref = route.task
  const task = useLatest('app.item', { ref: ref ?? '' }, { active, skip: !ref, scopes: ['tasks'] }).data?.item
  const openedAt = React.useMemo(() => new Date().toISOString(), [ref])
  const mine = task?.ref === ref ? task : undefined
  const [title, status] = [mine?.title ?? null, mine?.status ?? null]
  const rooms = React.useMemo(() => sessions && roomList(sessions, runs ?? [], ref ? { ref, title, status, at: openedAt } : null), [sessions, runs, ref, title, status, openedAt])
  // 상태 · 날짜 · 주 묶음 (b01 §4-1-1)
  const groups = React.useMemo<RoomGroup[]>(() => (rooms ? roomGroups(rooms, new Date(), waits) : []), [rooms, waits])
  const dayLabel = (d: string) => (d === localDay() ? t('common.today') : d === localDay(-1) ? t('chat.yesterday') : shortDate(d))
  const groupTitle = (g: RoomGroup) =>
    g.kind === 'status' ? statusLabel(g.status) : g.kind === 'day' ? dayLabel(g.day) : g.from === g.to ? shortDate(g.from) : `${shortDate(g.from)} – ${shortDate(g.to)}`
  const isOn = (s: Room) => route.task === s.task_ref
  const routeOf = (s: Room) => taskRoute(s.task_ref!)
  // 주 묶음은 접혀 있다가, 고른 방이 든 주는 펼친다
  const [openWeeks, setOpenWeeks] = React.useState<ReadonlySet<string>>(() => new Set())
  const picked = groups.find((g) => g.kind === 'week' && g.rooms.some(isOn))?.key
  React.useEffect(() => {
    if (picked) setOpenWeeks((s) => (s.has(picked) ? s : new Set([...s, picked])))
  }, [picked])
  const toggleWeek = (key: string) =>
    setOpenWeeks((s) => {
      const next = new Set(s)
      if (!next.delete(key)) next.add(key)
      return next
    })
  // 아래 입력의 「보낼 곳」에서 고를 수 있는 방: 요즘 것부터
  useRoomChoices(
    active && rooms
      ? [...rooms]
          .sort((a, b) => b.last_at.localeCompare(a.last_at))
          .slice(0, CHOICES)
          .map((s) => ({ key: `task:${s.task_ref}`, label: s.title ?? s.task_ref ?? t('chat.untitled'), route: routeOf(s) }))
      : null,
  )

  return (
    <aside data-tour="rooms-list" className="flex h-full flex-col bg-bg">
      <ScrollArea className="flex-1">
        <div className={cn('flex flex-col gap-2 px-2 pt-2', !route.task ? 'pb-float-clear' : 'pb-3')}>
          <ListRow
            data-testid="room-new-task"
            size="sm"
            selected={!route.task}
            leading={<Plus className="size-3.5 text-ink2" />}
            title={t('shell.new_task')}
            onClick={() => shellAction('new_task')}
          />
          {error ? <ErrorLine className="px-2" onRetry={reload} retryLabel={t('common.retry')}>{error}</ErrorLine> : null}
          {!rooms && !error ? <SkeletonList rows={6} className="px-1" /> : null}
          {rooms && !rooms.length ? <EmptyState compact title={t('chat.no_rooms')} /> : null}
          {groups.map((g) => (
            <Section
              key={g.key}
              title={groupTitle(g)}
              count={g.rooms.length}
              open={g.kind !== 'week' || openWeeks.has(g.key)}
              onToggle={g.kind === 'week' ? () => toggleWeek(g.key) : undefined}
              className="[&>div:first-child]:px-2"
              bodyClassName="flex flex-col gap-px"
            >
              {g.rooms.map((s) => {
                const row = {
                  selected: isOn(s),
                  trail: <span className="tabular-nums">{g.kind === 'day' ? hhmm(s.last_at) : dayTime(s.last_at)}</span>,
                  note: modelLabel(s.model),
                  onClick: () => go(routeOf(s)),
                }
                return <TaskRow key={s.id} size="sm" item={{ ref: s.task_ref!, title: s.title, status: s.task_status }} live={live.get(s.task_ref!)} waits={waits.has(s.task_ref!)} {...row} />
              })}
            </Section>
          ))}
        </div>
      </ScrollArea>
    </aside>
  )
}
