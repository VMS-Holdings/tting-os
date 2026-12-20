// 대화 탭(할 일 방)과 일반 대화(할 일 없는 대화 · 터미널 세션)가 같이 쓰는 화면: 맨 위 제목 줄, 왼쪽 날짜별 목록, 오른쪽 할 일 작업대 또는 대화.
// 바탕화면 형태의 대화 창은 두 종류를 한 목록의 두 섹션으로 보여 주고(ChatSidebar), 그동안 화면은 자기 목록을 접는다.
import { Button, cn, EmptyState, ErrorLine, IconButton, ListRow, PaneHead, ResizeHandle, ScrollArea, Section, SkeletonList, Split, SplitPanel, Tooltip } from '@tting-os/ui'
import { MessageSquare, MessagesSquare, Plus, SquareCheck, SquareTerminal } from 'lucide-react'
import * as React from 'react'
import type { LiveKind, Run, Session } from '../../api-types'
import { dayTime, hhmm, localDay, shortDate, useT } from '../../i18n'
import { type LiveKinds, useLiveKinds, withoutOpen } from '../../parts/live'
import { useChatEvents } from '../../parts/live-chat'
import { FilesButton } from '../../parts/files'
import { modelLabel } from '../../parts/models'
import { Screen, TaskScreen } from '../../parts/screen'
import { LiveBadge, statusLabel, TaskRow } from '../../parts/task'
import { shellAction } from '../../shell/actions'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { useRoomChoices } from '../../shell/float'
import { chatRoute, go, replace, type ScreenProps, taskRoute } from '../../shell/nav'
import { forgetChat } from '../../shell/views'
import { ChatPane } from './ChatPane'
import { RoomHeadActions } from './RoomHead'
import { TaskBench } from './TaskBench'
import { useSeen } from './seen'
import { useWide } from '../../parts/preview/wide'
import { byDay, type Room, type RoomGroup, roomGroups, roomList } from './room-list'
import { useChatTarget, useSession } from './useSession'

/** 「보낼 곳」 메뉴에 보일 방의 수 */
const CHOICES = 8
/** 왼쪽 방 목록 폭 (px): 처음 · 가장 좁게 · 가장 넓게 */
const LIST_WIDTH = 264
const LIST_MIN = 200
const LIST_MAX = 640

/** 실행 중 표시 · 턴 수가 바뀌는 이벤트 */
const TURN_EVENTS: ReadonlySet<string> = new Set(['turn', 'done', 'error', 'closed'])

/** 두 종류를 한 목록에 보여 주는 곳 안이면 화면은 자기 목록을 접는다 */
export const SharedRoomList = React.createContext(false)

async function createChat(model: string | undefined): Promise<Session | undefined> {
  const s = await act('chat.create', { model })
  if (s) go(chatRoute(s.id))
  return s
}

export default function RoomsScreen(p: ScreenProps) {
  return <Rooms {...p} kind="task" />
}

export function ChatsScreen(p: ScreenProps) {
  return <Rooms {...p} kind="free" />
}

function Rooms({ route, active, kind }: ScreenProps & { kind: 'task' | 'free' }) {
  const t = useT()
  const free = kind === 'free'
  const wide = useWide()
  const rooms = useLatest('chat.rooms', { kind }, { active, scopes: free ? ['chat'] : ['chat', 'tasks'] })
  const runs = useLatest('runs.list', { limit: 200 }, { active, skip: free, scopes: ['tasks'] })
  useServerEvent((e) => {
    if (e.kind === 'run') runs.reload()
    if (e.kind === 'chat' && TURN_EVENTS.has(e.data.type)) rooms.reload()
  })
  const agents = useLatest('agents.overview', {}, { active })
  const kinds = useLiveKinds(active)
  const live = React.useMemo(() => withoutOpen(kinds, free ? undefined : route.task), [kinds, free, route.task])

  const newChat = async () => {
    if (await createChat(agents.data?.system_models.conversation)) rooms.reload()
  }
  const newChatButton = (testid?: string) => (
    <Button onClick={() => void newChat()} data-testid={testid}>
      <Plus />
      {t('chat.new_chat')}
    </Button>
  )

  let main: React.ReactNode
  if (!free && route.task) main = <TaskBench key={route.task} taskRef={route.task} live={live.get(route.task)} runId={route.run} out={route.out} seq={route.seq} active={active} />
  else if (free && route.session) {
    const s = rooms.data?.items.find((x) => x.id === route.session)
    main = <FreeRoom key={route.session} id={route.session} live={live.get(route.session)} meta={s} models={agents.data?.chat_models} seq={route.seq} active={active} onChanged={rooms.reload} />
  } else if (rooms.data && !rooms.data.items.length)
    main = (
      <div data-testid="rooms-none" className="h-full">
        <EmptyState
          className="h-full"
          icon={<MessagesSquare />}
          title={t('chat.no_rooms')}
          description={t(free ? 'chat.no_chats_desc' : 'chat.no_rooms_desc')}
          action={
            free ? (
              newChatButton()
            ) : (
              <Button variant="primary" onClick={() => shellAction('new_task')}>
                <Plus />
                {t('tasks.first_task')}
              </Button>
            )
          }
        />
      </div>
    )
  // 할 일 방을 고르지 않았으면 아래 입력은 새 할 일이다
  else
    main = (
      <EmptyState
        className="h-full"
        icon={<MessagesSquare />}
        title={t(free ? 'chat.pick_chat' : 'shell.new_task')}
        description={t(free ? 'chat.pick_chat_hint' : 'chat.new_task_hint')}
      />
    )

  const Frame = free ? Screen : TaskScreen
  // 크게: 칸을 갈아 끼우면 작업대가 다시 만들어져 열린 결과물이 닫힌다 — 감추기만 한다
  const shared = React.useContext(SharedRoomList)
  const folded = shared || (wide && !free && !!route.task)
  return (
    <Frame
      title={t(free ? 'shell.nav_chats' : 'shell.view_chatting')}
      description={rooms.data ? t(free ? 'chat.chats_count' : 'chat.rooms_count', { n: rooms.data.items.length }) : undefined}
      actions={free ? newChatButton('new-chat') : undefined}
    >
      <Split orientation="horizontal" className="flex-1" storageKey={free ? 'chats-list' : 'rooms-list'}>
        <SplitPanel id="list" hidden={folded} defaultSize={LIST_WIDTH} minSize={LIST_MIN} maxSize={LIST_MAX} groupResizeBehavior="preserve-pixel-size">
          <RoomList free={free} rooms={rooms.data?.items} runs={runs.data?.items} live={live} active={active} error={rooms.error} reload={rooms.reload} route={route} />
        </SplitPanel>
        <ResizeHandle label={t('chat.resize')} hidden={folded} />
        <SplitPanel id="main" minSize={360}>
          {main}
        </SplitPanel>
      </Split>
    </Frame>
  )
}

/** 방 목록의 줄들: 새 할 일 줄과 상태 · 날짜 묶음 */
function RoomRows({
  free,
  rooms: sessions,
  runs,
  live,
  active,
  error,
  reload,
  route,
}: {
  free: boolean
  rooms: Session[] | undefined
  runs: Run[] | undefined
  live: LiveKinds
  active: boolean
  error: string | null
  reload: () => void
  route: ScreenProps['route']
}) {
  const t = useT()
  const ref = free ? undefined : route.task
  const task = useLatest('app.item', { ref: ref ?? '' }, { active, skip: !ref, scopes: ['tasks'] }).data?.item
  const openedAt = React.useMemo(() => new Date().toISOString(), [ref])
  const mine = task?.ref === ref ? task : undefined
  const [title, status] = [mine?.title ?? null, mine?.status ?? null]
  const rooms = React.useMemo(() => sessions && roomList(sessions, runs ?? [], ref ? { ref, title, status, at: openedAt } : null, free), [sessions, runs, ref, title, status, openedAt, free])
  // 일반 대화는 날짜별, 할 일 방은 상태 · 날짜 · 주 묶음(b01 §4-1-1)
  const groups = React.useMemo<RoomGroup[]>(
    () => (!rooms ? [] : free ? byDay(rooms).map(([day, list]) => ({ kind: 'day', key: `day:${day}`, day, rooms: list })) : roomGroups(rooms)),
    [rooms, free],
  )
  const dayLabel = (d: string) => (d === localDay() ? t('common.today') : d === localDay(-1) ? t('chat.yesterday') : shortDate(d))
  const groupTitle = (g: RoomGroup) =>
    g.kind === 'status' ? statusLabel(g.status) : g.kind === 'day' ? dayLabel(g.day) : g.from === g.to ? shortDate(g.from) : `${shortDate(g.from)} – ${shortDate(g.to)}`
  // 한 목록에 두 종류가 같이 있으면 다른 종류의 화면을 보는 동안에는 고른 줄이 없다
  const here = route.screen !== (free ? 'rooms' : 'chats')
  const isOn = (s: Room) => here && (free ? route.session === s.id : route.task === s.task_ref)
  const routeOf = (s: Room) => (!free && s.task_ref ? taskRoute(s.task_ref) : chatRoute(s.id))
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
          .map((s) => ({ key: !free && s.task_ref ? `task:${s.task_ref}` : `room:${s.id}`, label: s.title ?? s.task_ref ?? t('chat.untitled'), route: routeOf(s) }))
      : null,
  )

  return (
    <>
      {free ? null : (
        <ListRow
          data-testid="room-new-task"
          size="sm"
          selected={here && !route.task}
          leading={<Plus className="size-3.5 text-ink2" />}
          title={t('shell.new_task')}
          onClick={() => shellAction('new_task')}
        />
      )}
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
              note: [s.kind === 'terminal' ? t('chat.terminal') : null, free && s.from_free && s.task_title ? t('chat.made_task', { title: s.task_title }) : null, modelLabel(s.model)].filter(Boolean).join(' · '),
              onClick: () => go(routeOf(s)),
            }
            return !free && s.task_ref ? (
              <TaskRow key={s.id} size="sm" item={{ ref: s.task_ref, title: s.title, status: s.task_status }} live={live.get(s.task_ref)} {...row} />
            ) : (
              <ChatRow key={s.id} room={s} live={live.get(s.id)} {...row} />
            )
          })}
        </Section>
      ))}
    </>
  )
}

function RoomList(p: React.ComponentProps<typeof RoomRows>) {
  return (
    <aside data-tour="rooms-list" className="flex h-full flex-col bg-bg">
      <ScrollArea className="flex-1">
        <div className={cn('flex flex-col gap-2 px-2 pt-2', p.free || !p.route.task ? 'pb-float-clear' : 'pb-3')}>
          <RoomRows {...p} />
        </div>
      </ScrollArea>
    </aside>
  )
}

type ChatKind = 'task' | 'free'

/** 바탕화면 형태의 대화 창 왼쪽: 할 일 대화와 일반 대화를 한 목록의 두 섹션으로 보여 준다 */
export function ChatSidebar({ route, active }: ScreenProps) {
  const t = useT()
  const task = useLatest('chat.rooms', { kind: 'task' }, { active, scopes: ['chat', 'tasks'] })
  const free = useLatest('chat.rooms', { kind: 'free' }, { active, scopes: ['chat'] })
  const runs = useLatest('runs.list', { limit: 200 }, { active, scopes: ['tasks'] })
  useServerEvent((e) => {
    if (e.kind === 'run') runs.reload()
    if (e.kind === 'chat' && TURN_EVENTS.has(e.data.type)) {
      task.reload()
      free.reload()
    }
  })
  const agents = useLatest('agents.overview', {}, { active })
  const kinds = useLiveKinds(active)
  const onTask = route.screen !== 'chats'
  const live = React.useMemo(() => withoutOpen(kinds, onTask ? route.task : undefined), [kinds, onTask, route.task])
  const [shut, setShut] = React.useState<ReadonlySet<ChatKind>>(() => new Set())
  const toggle = (k: ChatKind) =>
    setShut((s) => {
      const next = new Set(s)
      if (!next.delete(k)) next.add(k)
      return next
    })
  const newChat = async () => {
    if (await createChat(agents.data?.system_models.conversation)) free.reload()
  }
  const section = { className: '[&>div:first-child]:px-2', bodyClassName: 'flex flex-col gap-2' }
  return (
    <aside data-testid="chat-sidebar" className="flex h-full w-pane-md shrink-0 flex-col border-r border-line bg-bg">
      <ScrollArea className="flex-1">
        <div className="flex flex-col gap-3 px-2 pt-2 pb-3">
          <Section title={t('chat.task_chat')} count={task.data?.items.length} open={!shut.has('task')} onToggle={() => toggle('task')} {...section}>
            <RoomRows free={false} rooms={task.data?.items} runs={runs.data?.items} live={live} active={active && onTask} error={task.error} reload={task.reload} route={route} />
          </Section>
          <Section
            title={t('shell.nav_chats')}
            count={free.data?.items.length}
            open={!shut.has('free')}
            onToggle={() => toggle('free')}
            actions={
              <IconButton label={t('chat.new_chat')} size="sm" data-testid="chat-sidebar-new" onClick={() => void newChat()}>
                <Plus />
              </IconButton>
            }
            {...section}
          >
            <RoomRows free rooms={free.data?.items} runs={undefined} live={live} active={active && !onTask} error={free.error} reload={free.reload} route={route} />
          </Section>
        </div>
      </ScrollArea>
    </aside>
  )
}

/** 할 일이 없는 대화 한 줄: `sm` 할 일 줄과 같은 모양 */
function ChatRow({ room, live, trail, note, ...p }: { room: Room; live?: LiveKind; trail: React.ReactNode; note: string; selected: boolean; onClick: () => void }) {
  const t = useT()
  return (
    <ListRow
      size="sm"
      leading={<span className="text-ink2 [&_svg]:size-3.5">{room.kind === 'terminal' ? <SquareTerminal /> : <MessageSquare />}</span>}
      title={room.title ?? t('chat.untitled')}
      subtitle={
        <span className="flex min-w-0 items-center gap-1.5">
          <LiveBadge kind={live} />
          <span className="truncate">{note}</span>
        </span>
      }
      meta={trail}
      {...p}
    />
  )
}

/** 자유 대화 · 터미널 세션 */
function FreeRoom({
  id,
  live,
  meta,
  models,
  seq,
  active,
  onChanged,
}: {
  id: string
  live: LiveKind | undefined
  meta: Session | undefined
  models: string[] | undefined
  seq?: number
  active: boolean
  onChanged: () => void
}) {
  const t = useT()
  const room = useLatest('chat.room', { session: id }, { active, scopes: ['chat'] })
  const s = room.data ?? meta
  // 할 일 방의 대화를 이 주소로 열었으면(옛 주소) 대화 탭의 그 방으로 옮긴다.
  // 일반 대화로 시작해 할 일이 생긴 대화는 여기 그대로 두고, 그 할 일로 가는 단추를 보인다.
  const linked = s?.id === id && s.kind === 'app' && s.from_free ? s.task_ref : null
  const taskRef = s?.id === id && s.kind === 'app' && !s.from_free ? s.task_ref : null
  React.useEffect(() => {
    if (!taskRef || !active) return
    forgetChat()
    replace(taskRoute(taskRef))
  }, [taskRef, active])
  const view = useSession(id, active)
  useChatEvents(id, (c) => TURN_EVENTS.has(c.type) && room.reload())
  // 할 일에 붙은 일반 대화는 그 할 일의 대화다: 여기서 보고 있는 답도 읽은 것이다
  useSeen(linked ? id : null, active)
  useChatTarget(
    view,
    active
      ? {
          key: `room:${id}`,
          label: s?.title ?? t('chat.untitled'),
          placeholder: t('chat.placeholder'),
          session: s ?? null,
          models,
          send: (text, files) => act('chat.send', { session: id, text, ...(files.length ? { files } : {}) }),
          stop: () => void act('chat.stop', { session: id }),
          onModelChanged: room.reload,
        }
      : null,
  )
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PaneHead
        title={s?.title ?? t('chat.untitled')}
        actions={
          s ? (
            <>
              <LiveBadge kind={live} />
              {linked ? (
                <Tooltip content={t('chat.open_task')}>
                  <Button size="sm" variant="ghost" data-testid="chat-task-link" className="max-w-60" onClick={() => go(taskRoute(linked))}>
                    <SquareCheck />
                    <span className="truncate">{s.task_title || linked}</span>
                  </Button>
                </Tooltip>
              ) : null}
              <span className="text-meta text-ink2">
                {s.kind === 'terminal' ? `${t('chat.terminal')} · ` : ''}
                {t('chat.turns', { n: s.turns })} · ${s.cost_usd.toFixed(2)}
              </span>
              <FilesButton session={id} active={active} />
              <RoomHeadActions
                session={s}
                deletable
                onChanged={() => {
                  room.reload()
                  onChanged()
                }}
              />
            </>
          ) : undefined
        }
      />
      <div className="mx-auto min-h-0 w-full max-w-page flex-1">
        <ChatPane session={id} view={view} highlightSeq={seq} />
      </div>
    </div>
  )
}
