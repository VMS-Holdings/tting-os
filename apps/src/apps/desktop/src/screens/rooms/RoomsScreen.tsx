// 대화 탭(할 일 방)과 일반 대화(할 일 없는 대화 · 터미널 세션)가 같이 쓰는 화면: 맨 위 제목 줄, 왼쪽 날짜별 목록, 오른쪽 할 일 작업대 또는 대화
import { Button, Dot, EmptyState, ErrorLine, ListRow, ScrollArea, Section, SkeletonList } from '@tting-os/ui'
import { Hash, MessageSquare, MessagesSquare, Plus, SquareTerminal } from 'lucide-react'
import * as React from 'react'
import type { Run, Session } from '../../api-types'
import { hhmm, localDay, shortDate, useT } from '../../i18n'
import { useChatEvents } from '../../parts/live-chat'
import { refLabel } from '../../parts/task-source'
import { FilesButton } from '../../parts/files'
import { modelLabel } from '../../parts/models'
import { Screen } from '../../parts/screen'
import { shellAction } from '../../shell/actions'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { useRoomChoices } from '../../shell/float'
import { chatRoute, go, replace, type ScreenProps, taskRoute } from '../../shell/nav'
import { forgetChat } from '../../shell/views'
import { ChatPane } from './ChatPane'
import { RoomHeadActions } from './RoomHead'
import { TaskBench } from './TaskBench'
import { byDay, type Room, roomList } from './room-list'
import { useSession } from './useSession'

/** 「보낼 곳」 메뉴에 보일 방의 수 */
const CHOICES = 8

/** 실행 중 표시 · 턴 수가 바뀌는 이벤트 */
const TURN_EVENTS: ReadonlySet<string> = new Set(['turn', 'done', 'error', 'closed'])

export default function RoomsScreen(p: ScreenProps) {
  return <Rooms {...p} kind="task" />
}

export function ChatsScreen(p: ScreenProps) {
  return <Rooms {...p} kind="free" />
}

function Rooms({ route, active, kind }: ScreenProps & { kind: 'task' | 'free' }) {
  const t = useT()
  const free = kind === 'free'
  const rooms = useLatest('chat.rooms', { kind }, { active, scopes: free ? ['chat'] : ['chat', 'tasks'] })
  const runs = useLatest('runs.list', { limit: 200 }, { active, skip: free, scopes: ['tasks'] })
  useServerEvent((e) => {
    if (e.kind === 'run') runs.reload()
    if (e.kind === 'chat' && TURN_EVENTS.has(e.data.type)) rooms.reload()
  })
  const agents = useLatest('agents.overview', {}, { active })

  const newChat = async () => {
    const s = await act('chat.create', { model: agents.data?.system_models.conversation })
    if (s) {
      rooms.reload()
      go(chatRoute(s.id))
    }
  }
  const newChatButton = (testid?: string) => (
    <Button onClick={() => void newChat()} data-testid={testid}>
      <Plus />
      {t('chat.new_chat')}
    </Button>
  )

  let main: React.ReactNode
  if (!free && route.task) main = <TaskBench key={route.task} taskRef={route.task} runId={route.run} seq={route.seq} active={active} />
  else if (free && route.session) {
    const s = rooms.data?.items.find((x) => x.id === route.session)
    main = <FreeRoom key={route.session} id={route.session} meta={s} models={agents.data?.chat_models} seq={route.seq} active={active} onChanged={rooms.reload} />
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

  return (
    <Screen
      head={free ? 'new' : 'float'}
      title={t(free ? 'shell.nav_chats' : 'shell.view_chatting')}
      description={rooms.data ? t(free ? 'chat.chats_count' : 'chat.rooms_count', { n: rooms.data.items.length }) : undefined}
      actions={free ? newChatButton('new-chat') : undefined}
    >
      <div className="flex min-h-0 flex-1">
        <RoomList free={free} rooms={rooms.data?.items} runs={runs.data?.items} active={active} error={rooms.error} reload={rooms.reload} route={route} />
        <div className="min-w-0 flex-1">{main}</div>
      </div>
    </Screen>
  )
}

function RoomList({
  free,
  rooms: sessions,
  runs,
  active,
  error,
  reload,
  route,
}: {
  free: boolean
  rooms: Session[] | undefined
  runs: Run[] | undefined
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
  const rooms = React.useMemo(() => sessions && roomList(sessions, runs ?? [], ref ? { ref, title, status, at: openedAt } : null), [sessions, runs, ref, title, status, openedAt])
  const days = React.useMemo(() => byDay(rooms ?? []), [rooms])
  const dayLabel = (d: string) => (d === localDay() ? t('common.today') : d === localDay(-1) ? t('chat.yesterday') : shortDate(d))
  const isOn = (s: Room) => (free ? route.session === s.id : route.task === s.task_ref)
  const routeOf = (s: Room) => (!free && s.task_ref ? taskRoute(s.task_ref) : chatRoute(s.id))
  // 아래 입력의 「보낼 곳」에서 고를 수 있는 방: 요즘 것부터
  useRoomChoices(
    active && rooms
      ? days
          .flatMap(([, list]) => list)
          .slice(0, CHOICES)
          .map((s) => ({ key: !free && s.task_ref ? `task:${s.task_ref}` : `room:${s.id}`, label: s.title ?? s.task_ref ?? t('chat.untitled'), route: routeOf(s) }))
      : null,
  )

  return (
    <aside data-tour="rooms-list" className="flex h-full w-pane-md shrink-0 flex-col border-r border-line bg-bg">
      <ScrollArea className="flex-1">
        <div className="flex flex-col gap-2 px-2 pt-2 pb-float-clear">
          {free ? null : (
            <ListRow
              data-testid="room-new-task"
              className="min-h-9 py-1.5 pr-2 pl-2"
              selected={!route.task}
              leading={<Plus className="size-4 text-ink2" />}
              title={t('shell.new_task')}
              onClick={() => shellAction('new_task')}
            />
          )}
          {error ? <ErrorLine className="px-2" onRetry={reload} retryLabel={t('common.retry')}>{error}</ErrorLine> : null}
          {!rooms && !error ? <SkeletonList rows={6} className="px-1" /> : null}
          {rooms && !rooms.length ? <EmptyState compact title={t('chat.no_rooms')} /> : null}
          {days.map(([day, list]) => (
            <Section key={day} title={dayLabel(day)} count={list.length} className="[&>div:first-child]:px-2" bodyClassName="flex flex-col gap-px">
              {list.map((s) => (
                <ListRow
                  key={s.id}
                  className="min-h-9 py-1.5 pr-2 pl-2"
                  selected={isOn(s)}
                  leading={
                    <span className="text-ink2 [&_svg]:size-4">
                      {s.kind === 'terminal' ? (<SquareTerminal />) : s.task_ref ? (<Hash />) : (<MessageSquare />)}
                    </span>
                  }
                  title={s.title ?? s.task_ref ?? t('chat.untitled')}
                  subtitle={[refLabel(s.task_ref), s.kind === 'terminal' ? t('chat.terminal') : null, modelLabel(s.model)].filter(Boolean).join(' · ')}
                  meta={
                    <>
                      {s.busy ? <Dot tone="warn" pulse /> : null}
                      <span className="text-meta tabular-nums">{hhmm(s.last_at)}</span>
                    </>
                  }
                  onClick={() => go(routeOf(s))}
                />
              ))}
            </Section>
          ))}
        </div>
      </ScrollArea>
    </aside>
  )
}

/** 자유 대화 · 터미널 세션 */
function FreeRoom({
  id,
  meta,
  models,
  seq,
  active,
  onChanged,
}: {
  id: string
  meta: Session | undefined
  models: string[] | undefined
  seq?: number
  active: boolean
  onChanged: () => void
}) {
  const t = useT()
  const room = useLatest('chat.room', { session: id }, { active, scopes: ['chat'] })
  const s = room.data ?? meta
  // 할 일 방의 대화를 이 주소로 열었으면(옛 주소 · 대화에서 할 일이 생겼을 때) 대화 탭의 그 방으로 옮긴다
  const taskRef = s?.id === id && s.kind === 'app' ? s.task_ref : null
  React.useEffect(() => {
    if (!taskRef || !active) return
    forgetChat()
    replace(taskRoute(taskRef))
  }, [taskRef, active])
  const view = useSession(id, active)
  useChatEvents(id, (c) => TURN_EVENTS.has(c.type) && room.reload())
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex h-12 shrink-0 items-center gap-3 border-b border-line px-5">
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-body font-semibold text-ink">{s?.title ?? t('chat.untitled')}</h2>
        </div>
        {s ? (
          <span className="shrink-0 text-meta text-ink2">
            {s.kind === 'terminal' ? `${t('chat.terminal')} · ` : ''}
            {t('chat.turns', { n: s.turns })} · ${s.cost_usd.toFixed(2)}
          </span>
        ) : null}
        <FilesButton session={id} active={active} />
        {s ? (
          <RoomHeadActions
            session={s}
            deletable
            onChanged={() => {
              room.reload()
              onChanged()
            }}
          />
        ) : null}
      </div>
      <div className="mx-auto min-h-0 w-full max-w-page flex-1">
        <ChatPane
          target={s?.title ?? t('chat.untitled')}
          active={active}
          draftKey={`room:${id}`}
          session={id}
          view={view}
          meta={s ?? null}
          models={models}
          highlightSeq={seq}
          placeholder={t('chat.placeholder')}
          onSend={(text, files) => act('chat.send', { session: id, text, ...(files.length ? { files } : {}) })}
          onStop={() => void act('chat.stop', { session: id })}
          onModelChanged={room.reload}
        />
      </div>
    </div>
  )
}
