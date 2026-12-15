// 대화: 왼쪽 대화방 목록 (날짜별 · 할 일 방 · 자유 대화 · 터미널), 오른쪽 할 일 작업대 또는 대화
import { Button, Dot, EmptyState, ErrorLine, IconButton, ListRow, ScrollArea, Section, SkeletonList } from '@tting-os/ui'
import { Hash, MessageSquare, MessagesSquare, Plus, SquareTerminal } from 'lucide-react'
import * as React from 'react'
import type { Session } from '../../api-types'
import { hhmm, localDay, shortDate, useT } from '../../i18n'
import { modelLabel } from '../../parts/models'
import { act, useLatest } from '../../shell/data'
import { go, type ScreenProps, taskRoute } from '../../shell/nav'
import { ChatPane } from './ChatPane'
import { RoomHeadActions } from './RoomHead'
import { TaskBench } from './TaskBench'
import { useSession } from './useSession'

export default function RoomsScreen({ route, active }: ScreenProps) {
  const t = useT()
  const rooms = useLatest('chat.rooms', {}, { active, scopes: ['chats'] })
  const agents = useLatest('agents.overview', {}, { active })

  const newChat = async () => {
    const s = await act('chat.create', { model: agents.data?.system_models.conversation })
    if (s) {
      rooms.reload()
      go({ screen: 'rooms', session: s.id })
    }
  }

  let main: React.ReactNode
  if (route.task) main = <TaskBench key={route.task} taskRef={route.task} runId={route.run} seq={route.seq} active={active} />
  else if (route.session) {
    const s = rooms.data?.items.find((x) => x.id === route.session)
    main = <FreeRoom key={route.session} id={route.session} meta={s} models={agents.data?.chat_models} seq={route.seq} active={active} onChanged={rooms.reload} />
  } else
    main = (
      <EmptyState
        className="h-full"
        icon={<MessagesSquare />}
        title={t('chat.pick_room')}
        description={t('chat.pick_room_hint')}
        action={
          <Button onClick={() => void newChat()}>
            <Plus />
            {t('chat.new_chat')}
          </Button>
        }
      />
    )

  return (
    <div className="flex h-full min-h-0">
      <RoomList rooms={rooms.data?.items} error={rooms.error} reload={rooms.reload} route={route} onNew={() => void newChat()} />
      <div className="min-w-0 flex-1">{main}</div>
    </div>
  )
}

function RoomList({
  rooms,
  error,
  reload,
  route,
  onNew,
}: {
  rooms: Session[] | undefined
  error: string | null
  reload: () => void
  route: ScreenProps['route']
  onNew: () => void
}) {
  const t = useT()
  const days = React.useMemo(() => {
    const m = new Map<string, Session[]>()
    for (const s of [...(rooms ?? [])].sort((a, b) => b.last_at.localeCompare(a.last_at))) {
      const list = m.get(s.date) ?? []
      list.push(s)
      m.set(s.date, list)
    }
    return [...m.entries()].sort((a, b) => b[0].localeCompare(a[0]))
  }, [rooms])
  const dayLabel = (d: string) => (d === localDay() ? t('common.today') : d === localDay(-1) ? t('chat.yesterday') : shortDate(d))
  const isOn = (s: Session) => (s.task_ref ? route.task === s.task_ref : route.session === s.id)

  return (
    <aside data-tour="rooms-list" className="flex h-full w-pane-md shrink-0 flex-col border-r border-line bg-bg">
      <div className="flex h-12 shrink-0 items-center gap-2 border-b border-line pr-2 pl-4">
        <h1 className="min-w-0 flex-1 truncate text-body font-semibold text-ink">{t('chat.title')}</h1>
        <IconButton label={t('chat.new_chat')} onClick={onNew} data-testid="new-chat">
          <Plus />
        </IconButton>
      </div>
      <ScrollArea className="flex-1">
        <div className="flex flex-col gap-2 px-2 py-2">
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
                  subtitle={[s.task_ref, s.kind === 'terminal' ? t('chat.terminal') : null, modelLabel(s.model)].filter(Boolean).join(' · ')}
                  meta={
                    <>
                      {s.busy ? <Dot tone="accent" pulse /> : null}
                      <span className="text-meta tabular-nums">{hhmm(s.last_at)}</span>
                    </>
                  }
                  onClick={() => go(s.task_ref ? taskRoute(s.task_ref) : { screen: 'rooms', session: s.id })}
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
  const room = useLatest('chat.room', { session: id }, { active, scopes: ['chats'] })
  const s = room.data ?? meta
  const view = useSession(id, active)
  return (
    <div className="flex h-full min-h-0 flex-col">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line px-5">
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-body font-semibold text-ink">{s?.title ?? t('chat.untitled')}</h2>
        </div>
        {s ? (
          <span className="shrink-0 text-meta text-ink2">
            {s.kind === 'terminal' ? `${t('chat.terminal')} · ` : ''}
            {t('chat.turns', { n: s.turns })} · ${s.cost_usd.toFixed(2)}
          </span>
        ) : null}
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
      </header>
      <div className="mx-auto min-h-0 w-full max-w-page flex-1">
        <ChatPane
          draftKey={`room:${id}`}
          session={id}
          view={view}
          meta={s ?? null}
          models={models}
          highlightSeq={seq}
          placeholder={t('chat.placeholder')}
          onSend={(text) => act('chat.send', { session: id, text })}
          onStop={() => void act('chat.stop', { session: id })}
          onModelChanged={room.reload}
        />
      </div>
    </div>
  )
}
