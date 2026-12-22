// 일반 대화의 왼쪽 목록: 주제나 날짜로 묶는다. 맡긴 일은 맡긴 대화 아래에 접혀 있고, 접힌 묶음은 가장 급한 상태만 띄운다.
import {
  Button,
  cn,
  EmptyState,
  endPaneDrag,
  ErrorLine,
  IconButton,
  InlineEdit,
  ListRow,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  paneDragProps,
  PaneHead,
  ScrollArea,
  Section,
  Segmented,
  SkeletonList,
  usePaneDragging,
  usePaneDrop,
} from '@tting-task-manager/ui'
import { ChevronDown, ChevronRight, MessageSquare, MoreHorizontal, PanelLeftClose, PanelLeftOpen, Plus, SquareTerminal, Trash2, X } from 'lucide-react'
import * as React from 'react'
import type { LiveKind, Session, Topic } from '../../api-types'
import { hhmm, localDay, shortDate, useT } from '../../i18n'
import type { LiveKinds } from '../../parts/live'
import { urgent } from '../../parts/live-order'
import { modelLabel } from '../../parts/models'
import { LiveBadge } from '../../parts/task'
import { act } from '../../shell/data'
import { useRoomChoices } from '../../shell/float'
import { chatRoute, go } from '../../shell/nav'
import { DeleteChatDialog } from './DeleteChat'
import { chatPane, isChatPane, sessionOf } from './desk'
import { below, type ChatGroup, type ChatGroupBy, chatGroups, type ChatNode, type Room, roomList, topicFor } from './room-list'
import { useStored } from '../../parts/stored'

const CHOICES = 8

export function ChatList({
  rooms: sessions,
  topics,
  live,
  active,
  error,
  reload,
  session,
  open,
  peek,
  onFold,
  onPick,
  onNewChat,
  onDeleted,
}: {
  rooms: Session[] | undefined
  topics: Topic[]
  live: LiveKinds
  active: boolean
  error: string | null
  reload: () => void
  session: string | undefined
  /** 지금 배치에 열린 칸의 수와 그 주제 */
  open: { topic: string | null; n: number }
  peek?: boolean
  onFold: () => void
  onPick?: () => void
  onNewChat: (topic?: string) => void
  /** 줄에서 대화를 지웠다 (그 아래 맡긴 일도 함께 지워진다) */
  onDeleted: (session: string) => void
}) {
  const t = useT()
  const [by, setBy] = useStored<ChatGroupBy>('chats-group', 'topic')
  const [folded, setFolded] = React.useState<ReadonlySet<string>>(() => new Set())
  const [naming, setNaming] = React.useState<string | null>(null)
  const [deleting, setDeleting] = React.useState<Room | null>(null)
  const [skipped, setSkipped] = useStored<string[]>('chats-no-topic', [])
  const rooms = React.useMemo(() => sessions && roomList(sessions, [], null, true), [sessions])
  const groups = React.useMemo(() => (rooms ? chatGroups(rooms, topics, by) : []), [rooms, topics, by])
  const dragging = usePaneDragging()
  const dragged = dragging && isChatPane(dragging) ? rooms?.find((r) => r.id === sessionOf(dragging) && !r.parent_session_id) : undefined
  const title = (r: Room) => r.title ?? t('chat.untitled')
  const pick = (id: string) => (go(chatRoute(id)), onPick?.())
  useRoomChoices(
    active && rooms
      ? [...rooms]
          .filter((r) => !r.parent_session_id)
          .sort((a, b) => b.last_at.localeCompare(a.last_at))
          .slice(0, CHOICES)
          .map((s) => ({ key: `room:${s.id}`, label: title(s), route: chatRoute(s.id) }))
      : null,
  )
  const move = async (id: string, topic: string | null) => {
    if (await act('chat.set_topic', { session: id, topic })) reload()
  }
  const create = async (name: string, chats: string[] = []) => {
    const made = await act('chat.save_topic', { title: name })
    if (!made) return
    for (const id of chats) await act('chat.set_topic', { session: id, topic: made.id })
    reload()
    if (chats.length) setNaming(made.id)
  }
  const drop = (target: Room | Topic | null) => {
    const from = dragged
    endPaneDrag()
    if (!from) return
    if (!target || !('kind' in target)) return void move(from.id, target?.id ?? null)
    if (target.topic_id) return void move(from.id, target.topic_id)
    if (target.id !== from.id) void create(title(target), [target.id, from.id])
  }
  const dayLabel = (d: string) => (d === localDay() ? t('common.today') : d === localDay(-1) ? t('chat.yesterday') : shortDate(d))
  const toggle = (key: string) =>
    setFolded((s) => {
      const next = new Set(s)
      if (!next.delete(key)) next.add(key)
      return next
    })
  const rowOf = (n: ChatNode, g: ChatGroup) => {
    const like = g.kind === 'topic' && !g.topic && rooms && !skipped.includes(n.room.id) ? topicFor(n.room, rooms, topics) : null
    const topic = g.kind === 'day' ? topics.find((x) => x.id === n.room.topic_id)?.title : undefined
    return (
      <React.Fragment key={n.room.id}>
        <Drop on={!!dragged && dragged.id !== n.room.id} onDrop={() => drop(n.room)}>
          <ChatRow room={n.room} title={title(n.room)} topic={topic} live={urgent([live.get(n.room.id), ...below(n).map((c) => live.get(c.id))])?.kind} selected={session === n.room.id} onClick={() => pick(n.room.id)} onDelete={() => setDeleting(n.room)} />
        </Drop>
        {n.children.length ? <Delegated nodes={n.children} live={live} session={session} title={title} onPick={pick} onDelete={setDeleting} /> : null}
        {like ? (
          <div className="flex items-center gap-1.5 pl-8 text-min text-ink2" data-testid="topic-suggest">
            <span className="min-w-0 truncate">{t('chat.topic_same_folder', { name: like.title })}</span>
            <Button size="sm" onClick={() => void move(n.room.id, like.id)}>
              {t('chat.topic_join')}
            </Button>
            <IconButton size="sm" label={t('common.close')} onClick={() => setSkipped([...skipped, n.room.id])}>
              <X />
            </IconButton>
          </div>
        ) : null}
      </React.Fragment>
    )
  }
  return (
    <aside data-tour="rooms-list" className="flex h-full flex-col bg-bg">
      <PaneHead
        title={topics.length ? undefined : t('chat.chat_list')}
        leading={
          topics.length ? (
            <Segmented<ChatGroupBy>
              aria-label={t('chat.group_by')}
              value={by}
              onChange={setBy}
              options={[
                { value: 'topic', label: t('chat.by_topic') },
                { value: 'day', label: t('chat.by_day') },
              ]}
            />
          ) : undefined
        }
        actions={
          peek ? (
            <Button size="sm" variant="ghost" onClick={onFold} data-testid="list-keep">
              <PanelLeftOpen />
              {t('chat.list_keep')}
            </Button>
          ) : (
            <IconButton size="sm" label={t('chat.list_fold')} onClick={onFold} data-testid="list-fold">
              <PanelLeftClose />
            </IconButton>
          )
        }
      />
      <ScrollArea className="flex-1">
        <div className={cn('flex flex-col gap-2 px-2 pt-2', peek ? 'pb-3' : 'pb-float-clear')}>
          {error ? (
            <ErrorLine className="px-2" onRetry={reload} retryLabel={t('common.retry')}>
              {error}
            </ErrorLine>
          ) : null}
          {!rooms && !error ? <SkeletonList rows={6} className="px-1" /> : null}
          {rooms && !rooms.length ? <EmptyState compact title={t('chat.no_rooms')} /> : null}
          {groups.map((g) =>
            g.kind === 'day' ? (
              <Section key={g.key} title={dayLabel(g.day)} count={g.rows.length} className="[&>div:first-child]:px-2" bodyClassName="flex flex-col gap-px">
                {g.rows.map((n) => rowOf(n, g))}
              </Section>
            ) : (
              <section key={g.key} className="flex flex-col gap-px" data-topic={g.topic?.id ?? ''}>
                <Drop on={!!dragged && (dragged.topic_id ?? null) !== (g.topic?.id ?? null)} onDrop={() => drop(g.topic)}>
                  <TopicHead
                    topic={g.topic}
                    count={g.rows.length}
                    folded={folded.has(g.key)}
                    onToggle={() => toggle(g.key)}
                    state={folded.has(g.key) ? urgent(g.rows.flatMap((n) => [n.room, ...below(n)]).map((r) => live.get(r.id))) : null}
                    panes={g.topic && open.topic === g.topic.id && open.n > 1 ? open.n : 0}
                    naming={!!g.topic && naming === g.topic.id}
                    onNaming={(on) => setNaming(on ? (g.topic?.id ?? null) : null)}
                    onOpen={g.rows[0] ? () => pick(lastIn(g.rows, session)) : undefined}
                    onNewChat={() => onNewChat(g.topic?.id)}
                    reload={reload}
                  />
                </Drop>
                {folded.has(g.key) ? null : g.rows.map((n) => rowOf(n, g))}
              </section>
            ),
          )}
          {rooms?.length ? <NewTopic onCreate={(name) => void create(name)} /> : null}
        </div>
      </ScrollArea>
      <DeleteChatDialog chat={deleting && { id: deleting.id, title: title(deleting) }} onClose={() => setDeleting(null)} onDeleted={onDeleted} />
    </aside>
  )
}

/** 주제를 누르면 여는 대화: 이미 그 주제의 대화를 보고 있으면 그대로, 아니면 가장 최근 것 */
const lastIn = (rows: ChatNode[], session: string | undefined) => (rows.some((n) => n.room.id === session || below(n).some((c) => c.id === session)) ? session! : rows[0]!.room.id)

function Drop({ on, onDrop, children }: { on: boolean; onDrop: () => void; children: React.ReactNode }) {
  const { ref, zone } = usePaneDrop<HTMLDivElement>(on, onDrop)
  // 끄는 동안에만 감싸면 줄이 새로 그려진다: 요소는 늘 두고 받는 일만 켠다
  return (
    <div ref={ref} data-drop-over={zone ? '' : undefined} className={cn('rounded-md', zone && 'bg-accent-soft outline-2 outline-accent')}>
      {children}
    </div>
  )
}

function TopicHead({
  topic,
  count,
  folded,
  onToggle,
  state,
  panes,
  naming,
  onNaming,
  onOpen,
  onNewChat,
  reload,
}: {
  topic: Topic | null
  count: number
  folded: boolean
  onToggle: () => void
  state: { kind: LiveKind; n: number } | null
  panes: number
  naming: boolean
  onNaming: (on: boolean) => void
  onOpen?: () => void
  onNewChat: () => void
  reload: () => void
}) {
  const t = useT()
  const name = topic?.title ?? t('chat.no_topic')
  if (topic && naming)
    return (
      <InlineEdit
        editing
        value={topic.title}
        label={t('chat.topic_name')}
        onCancel={() => onNaming(false)}
        onSave={(title) => {
          onNaming(false)
          void act('chat.save_topic', { id: topic.id, title }).then((r) => r && reload())
        }}
      />
    )
  return (
    <div className={cn('group/topic flex h-8 items-center gap-1 rounded-md pr-1 pl-0.5 hover:bg-hover', panes && 'bg-selected')}>
      <IconButton size="sm" noTooltip label={t(folded ? 'chat.topic_unfold' : 'chat.topic_fold', { name })} aria-expanded={!folded} onClick={onToggle}>
        {folded ? <ChevronRight /> : <ChevronDown />}
      </IconButton>
      <button type="button" className="flex min-w-0 flex-1 cursor-default items-center gap-1.5 self-stretch text-left" onClick={onOpen ?? onToggle}>
        <span className="truncate text-sub font-semibold text-ink">{name}</span>
        <span className="text-meta text-ink2 tabular-nums">{count}</span>
      </button>
      {state ? <LiveBadge kind={state.kind} n={state.n} /> : null}
      {panes ? <span className="shrink-0 text-meta text-ink2">{t('chat.panes_n', { n: panes })}</span> : null}
      {topic ? (
        <Menu>
          <MenuTrigger asChild>
            <IconButton size="sm" noTooltip label={t('chat.topic_menu', { name })} className="opacity-0 group-focus-within/topic:opacity-100 group-hover/topic:opacity-100 data-[state=open]:opacity-100">
              <MoreHorizontal />
            </IconButton>
          </MenuTrigger>
          <MenuContent>
            <MenuItem onSelect={onNewChat}>{t('chat.new_chat')}</MenuItem>
            <MenuItem onSelect={() => onNaming(true)}>{t('chat.topic_rename')}</MenuItem>
            <MenuSeparator />
            <MenuItem danger onSelect={() => void act('chat.delete_topic', { id: topic.id }).then((r) => r && reload())}>
              {t('chat.topic_delete')}
            </MenuItem>
          </MenuContent>
        </Menu>
      ) : null}
    </div>
  )
}

function NewTopic({ onCreate }: { onCreate: (title: string) => void }) {
  const t = useT()
  const [on, setOn] = React.useState(false)
  if (on)
    return (
      <InlineEdit
        editing
        value=""
        label={t('chat.topic_name')}
        onCancel={() => setOn(false)}
        onSave={(name) => (setOn(false), onCreate(name))}
      />
    )
  return (
    <Button size="sm" variant="ghost" className="self-start" onClick={() => setOn(true)} data-testid="new-topic">
      <Plus />
      {t('chat.new_topic')}
    </Button>
  )
}

function ChatRow({ room, title, topic, live, onDelete, ...p }: { room: Room; title: string; topic?: string; live?: LiveKind; selected: boolean; onClick: () => void; onDelete: () => void }) {
  const t = useT()
  const child = !!room.parent_session_id
  const note = [topic, room.kind === 'terminal' ? t('chat.terminal') : null, room.from_free && room.task_title ? t('chat.made_task', { title: room.task_title }) : null, child && room.role ? room.role : modelLabel(room.model)]
  return (
    <ListRow
      size="sm"
      leading={<span className="text-ink2 [&_svg]:size-3.5">{room.kind === 'terminal' ? <SquareTerminal /> : <MessageSquare />}</span>}
      title={title}
      subtitle={
        <span className="flex min-w-0 items-center gap-1.5">
          <LiveBadge kind={live} />
          <span className="truncate">{note.filter(Boolean).join(' · ')}</span>
        </span>
      }
      meta={
        // 시각과 지우기 단추가 한 자리를 쓴다: 줄에 올리거나 초점이 오면 단추로 바뀌고 제목 폭은 그대로다
        <span className="grid items-center justify-items-end *:col-start-1 *:row-start-1">
          {child ? null : <span className="tabular-nums group-focus-within:invisible group-hover:invisible">{hhmm(room.last_at)}</span>}
          <IconButton size="sm" label={t('common.delete')} className="invisible group-focus-within:visible group-hover:visible" onClick={(e) => (e.stopPropagation(), onDelete())} data-testid="chat-delete">
            <Trash2 />
          </IconButton>
        </span>
      }
      {...paneDragProps(chatPane(room.id), { title, hint: t('chat.pane_drag_open') })}
      {...p}
    />
  )
}

/** 맡긴 일: 한 줄로 접혀 상태마다 개수를 보이고, 누르면 펼친다. 다시 맡긴 일은 그 아래에 같은 모양으로 들어간다 */
function Delegated({ nodes, live, session, title, onPick, onDelete, deep }: { nodes: ChatNode[]; deep?: boolean; live: LiveKinds; session: string | undefined; title: (r: Room) => string; onPick: (id: string) => void; onDelete: (r: Room) => void }) {
  const t = useT()
  const rooms = nodes.flatMap((n) => [n.room, ...below(n)])
  const has = rooms.some((r) => r.id === session)
  const [open, setOpen] = React.useState(has)
  React.useEffect(() => {
    if (has) setOpen(true)
  }, [has])
  const kinds = rooms.map((r) => live.get(r.id))
  const states = [...new Set(kinds.filter((k): k is LiveKind => !!k))]
  return (
    <div className={cn('flex flex-col gap-px', deep ? 'pl-3' : 'pl-6')} data-testid="delegated">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="flex h-7 min-w-0 cursor-default items-center gap-1.5 rounded-md px-1.5 text-left text-meta text-ink2 hover:bg-hover hover:text-ink [&>svg]:size-3 [&>svg]:shrink-0">
        {open ? <ChevronDown /> : <ChevronRight />}
        <span className="truncate">{t('chat.delegated_n', { n: rooms.length })}</span>
        {open ? null : states.map((k) => <LiveBadge key={k} kind={k} n={kinds.filter((x) => x === k).length} />)}
      </button>
      {open
        ? nodes.map((n) => (
            <React.Fragment key={n.room.id}>
              <ChatRow room={n.room} title={title(n.room)} live={live.get(n.room.id)} selected={session === n.room.id} onClick={() => onPick(n.room.id)} onDelete={() => onDelete(n.room)} />
              {n.children.length ? <Delegated deep nodes={n.children} live={live} session={session} title={title} onPick={onPick} onDelete={onDelete} /> : null}
            </React.Fragment>
          ))
        : null}
    </div>
  )
}
