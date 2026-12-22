// 일반 대화 화면: 왼쪽 목록(주제 · 날짜), 오른쪽에 패인으로 나눈 대화와 파일. 칸이 하나면 전과 같은 한 대화 화면이다.
import { Button, EmptyState, hasPane, isLeaf, PaneGrid, type PaneNode, type PaneSide, paneLeaves, ResizeHandle, Split, SplitPanel, splitPane } from '@tting-task-manager/ui'
import { List, Maximize2, MessagesSquare, Minimize2, Plus } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { useLiveKinds, withoutOpen } from '../../parts/live'
import type { ModelCatalog } from '../../parts/models'
import { Screen } from '../../parts/screen'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { chatRoute, go, replace, type ScreenProps } from '../../shell/nav'
import { ChatBox, TURN_EVENTS } from './ChatBox'
import { ChatList } from './ChatList'
import { chatPane, filesPane, isChatPane, sessionOf, useDesk } from './desk'
import { FilesPane } from './FilesPane'
import { chatNodes, withDelegated } from './room-list'
import { usePaneLabels } from './pane-labels'
import { useStored } from '../../parts/stored'

/** 왼쪽 목록 폭 (px): 처음 · 가장 좁게 · 가장 넓게 */
const LIST_WIDTH = 264
const LIST_MIN = 200
const LIST_MAX = 640

export function ChatsScreen({ route, active }: ScreenProps) {
  const t = useT()
  const rooms = useLatest('chat.rooms', { kind: 'free' }, { active, scopes: ['chat'] })
  const topics = useLatest('chat.topics', {}, { active, scopes: ['chat'] })
  useServerEvent((e) => e.kind === 'chat' && TURN_EVENTS.has(e.data.type) && rooms.reload())
  const agents = useLatest('agents.overview', {}, { active })
  const kinds = useLiveKinds(active)
  const [folded, setFolded] = useStored('chats-list-folded', false)
  const [peek, setPeek] = React.useState(false)
  const [open, setOpen] = React.useState<{ topic: string | null; panes: string[] }>({ topic: null, panes: [] })
  const session = route.session
  const many = !!session && open.panes.length > 1
  const [solo, setSolo] = React.useState(false)
  React.useEffect(() => {
    if (!many) setSolo(false)
  }, [many])
  const shown = !session ? [] : solo ? [session] : open.panes.filter(isChatPane).map(sessionOf)
  // 대화 화면이 열린 채 다른 화면에 가 있으면 보고 있는 것이 아니다
  const live = React.useMemo(() => (active ? withoutOpen(kinds, shown) : kinds), [kinds, active, shown.join()])
  const reload = () => (rooms.reload(), topics.reload())
  /** 대화를 지금 보는 묶음(주제 · 주제 없음)으로 옮긴다. 목록을 다시 읽기 전에 먼저 고쳐 둔다: 아직 다른 주제인 대화는 칸에서 빠진다 */
  const moveTopic = (id: string, to: string | null) => {
    rooms.set((d) => {
      if (!d) return d
      const moved = new Set(withDelegated(d.items, id))
      return { items: d.items.map((r) => (moved.has(r.id) ? { ...r, topic_id: to } : r)) }
    })
    void act('chat.set_topic', { session: id, topic: to }).then(reload)
  }
  /** 목록에서 지운 대화가 열려 있으면 그 칸을 닫는다: 남은 대화를 고르고, 없으면 고른 것 없이 둔다 */
  const removed = (id: string) => {
    const gone = new Set(withDelegated(rooms.data?.items ?? [], id))
    if (session && gone.has(session)) {
      const next = open.panes.filter(isChatPane).map(sessionOf).find((x) => !gone.has(x))
      if (next) replace(chatRoute(next))
      else go({ screen: 'chats' })
    }
    rooms.set((d) => d && { items: d.items.filter((r) => !gone.has(r.id)) })
    reload()
  }

  const newChat = async (topic?: string | null) => {
    const s = await act('chat.create', { model: agents.data?.system_models.conversation, ...(topic ? { topic } : {}) })
    // 목록을 다시 읽기 전에 넣는다: 주제를 모르는 대화를 열면 나눈 칸이 잠깐 사라진다
    if (s) rooms.set((d) => d && { items: [s, ...d.items] })
    if (s) rooms.reload()
    return s?.id
  }
  const start = async (topic?: string | null) => {
    const id = await newChat(topic)
    if (id) go(chatRoute(id))
  }
  const newChatButton = (testid?: string) => (
    <Button onClick={() => void start(session ? open.topic : null)} data-testid={testid}>
      <Plus />
      {t('chat.new_chat')}
    </Button>
  )
  const list = (over?: boolean) => (
    <ChatList
      rooms={rooms.data?.items}
      topics={topics.data?.items ?? []}
      live={live}
      active={active}
      error={rooms.error}
      reload={reload}
      session={session}
      open={{ topic: open.topic, n: open.panes.length }}
      peek={over}
      onFold={() => (setFolded(!over), setPeek(false))}
      onPick={() => setPeek(false)}
      onNewChat={(topic) => void start(topic)}
      onDeleted={removed}
    />
  )
  const topic = topics.data?.items.find((x) => x.id === open.topic)
  const none = rooms.data && !rooms.data.items.length
  return (
    <Screen
      title={t('shell.nav_chats')}
      description={many ? [topic?.title, t('chat.panes_count', { n: open.panes.length })].filter(Boolean).join(' · ') : rooms.data ? t('chat.chats_count', { n: chatNodes(rooms.data.items).length }) : undefined}
      lead={
        folded || many ? (
          <>
            {folded ? (
              <Button size="sm" variant={peek ? 'accent' : 'secondary'} aria-expanded={peek} onClick={() => setPeek(!peek)} data-testid="list-peek">
                <List />
                {t('chat.chat_list')}
              </Button>
            ) : null}
            {many ? (
              <Button size="sm" aria-pressed={solo} onClick={() => setSolo(!solo)} data-testid="pane-solo">
                {solo ? <Minimize2 /> : <Maximize2 />}
                {t(solo ? 'chat.pane_all' : 'chat.pane_solo')}
              </Button>
            ) : null}
          </>
        ) : undefined
      }
      actions={newChatButton('new-chat')}
    >
      <Split orientation="horizontal" className="flex-1" storageKey="chats-list">
        {folded ? null : (
          <SplitPanel id="list" defaultSize={LIST_WIDTH} minSize={LIST_MIN} maxSize={LIST_MAX} groupResizeBehavior="preserve-pixel-size">
            {list()}
          </SplitPanel>
        )}
        {folded ? null : <ResizeHandle label={t('chat.resize')} />}
        <SplitPanel id="main" minSize={320}>
          {session ? (
            <ChatPanes
              session={session}
              seq={route.seq}
              active={active}
              solo={solo}
              onSplit={() => setSolo(false)}
              rooms={rooms.data?.items}
              topics={topics.data?.items}
              live={live}
              models={agents.data}
              onOpen={setOpen}
              onNewChat={newChat}
              onMove={moveTopic}
              reload={reload}
            />
          ) : (
            <div data-testid={none ? 'rooms-none' : undefined} className="h-full">
              <EmptyState
                className="h-full"
                icon={<MessagesSquare />}
                title={t(none ? 'chat.no_rooms' : 'chat.pick_chat')}
                description={t(none ? 'chat.no_chats_desc' : 'chat.pick_chat_hint')}
                action={none ? newChatButton() : undefined}
              />
            </div>
          )}
        </SplitPanel>
      </Split>
      {folded && peek ? (
        <>
          <button type="button" aria-label={t('common.close')} className="absolute inset-0 z-20 cursor-default" onClick={() => setPeek(false)} />
          <div className="absolute inset-y-2 left-2 z-30 w-pane-lg overflow-hidden rounded-lg border border-line shadow-pop" data-testid="list-over">
            {list(true)}
          </div>
        </>
      ) : null}
    </Screen>
  )
}

function ChatPanes({
  session,
  seq,
  active,
  solo,
  rooms,
  topics,
  live,
  models,
  onSplit,
  onOpen,
  onNewChat,
  onMove,
  reload,
}: {
  session: string
  seq?: number
  active: boolean
  solo: boolean
  rooms: Parameters<typeof useDesk>[1]
  topics: Parameters<typeof useDesk>[2]
  live: ReturnType<typeof useLiveKinds>
  models: ModelCatalog | undefined
  /** 옆에 하나 더 연다: 「하나만 보기」를 끝낸다 */
  onSplit: () => void
  onOpen: (o: { topic: string | null; panes: string[] }) => void
  onNewChat: (topic?: string | null) => Promise<string | undefined>
  /** 끌어 넣은 다른 주제의 대화를 이 주제로 옮긴다 */
  onMove: (session: string, topic: string | null) => void
  reload: () => void
}) {
  const t = useT()
  const desk = useDesk(session, rooms, topics)
  const labels = usePaneLabels()
  const { tree } = desk
  const topic = desk.topic?.id ?? null
  const panes = paneLeaves(tree)
  const selected = chatPane(session)
  React.useEffect(() => onOpen({ topic, panes }), [topic, panes.join()])
  React.useEffect(() => () => onOpen({ topic: null, panes: [] }), [])
  const [files, setFiles] = React.useState<Record<string, string>>({})
  const [writeIn, setWriteIn] = React.useState<string | null>(null)
  const isOpen = (id: string) => hasPane(tree, chatPane(id))
  const select = (open: string) => isChatPane(open) && open !== selected && replace(chatRoute(sessionOf(open)))
  const beside = (from: string, open: string, side: PaneSide) => {
    if (!hasPane(tree, open)) desk.setTree(splitPane(tree, from, open, side))
    onSplit()
    select(open)
  }
  const close = (open: string) => {
    const next = desk.close(open)
    if (!next) go({ screen: 'chats' })
    else if (open === selected) select(next)
  }
  const roomOf = (open: string) => rooms?.find((r) => r.id === sessionOf(open))
  /** 다른 주제에서 끌어온 대화: 놓으면 이 주제로 옮긴다 (배치가 주제마다 하나다) */
  const foreign = (open: string) => isChatPane(open) && (roomOf(open)?.topic_id ?? null) !== topic
  const onTree = (next: PaneNode, opened?: string, detail?: string) => {
    const chats = paneLeaves(next).filter(isChatPane)
    // 하나뿐인 대화 칸 가운데에 파일을 놓은 것: 볼 대화가 남지 않는 배치는 받지 않는다
    if (!chats.length) return
    if (opened && foreign(opened)) onMove(sessionOf(opened), topic)
    if (opened && !isChatPane(opened) && detail) setFiles((m) => ({ ...m, [sessionOf(opened)]: detail }))
    desk.setTree(next)
    if (!opened) return
    onSplit()
    // 파일 칸을 열면 말하던 대화는 그대로 고른 채다. 그 대화의 칸에 놓아 대화가 닫혔으면 남은 대화를 고른다
    if (isChatPane(opened)) select(opened)
    else if (!hasPane(next, selected)) select(chats[0]!)
  }
  // 끌어 놓아 여는 것: 대화(맡긴 일은 맡긴 대화의 주제를 따라가므로 같은 주제의 것만)와, 열린 대화가 만든 파일
  const accepts = (open: string) => {
    const r = roomOf(open)
    if (!r) return false
    return isChatPane(open) ? !foreign(open) || !r.parent_session_id : hasPane(tree, chatPane(r.id))
  }
  const note = (open: string) => (foreign(open) ? (desk.topic ? t('chat.pane_drop_to_topic', { name: desk.topic.title }) : t('chat.pane_drop_no_topic')) : null)
  return (
    <PaneGrid tree={tree} onTree={onTree} selected={selected} onSelect={select} only={solo && !isLeaf(tree) ? selected : null} accepts={accepts} note={note} labels={labels}>
      {(open, pane) => {
        const id = sessionOf(open)
        if (!isChatPane(open))
          return <FilesPane session={id} value={files[id] ?? null} onChange={(f) => setFiles((m) => ({ ...m, [id]: f }))} active={active && pane.shown} pane={pane} onClose={() => close(open)} />
        return (
          <ChatBox
            id={id}
            rooms={rooms}
            topics={topics ?? []}
            live={live}
            models={models}
            seq={pane.selected ? seq : undefined}
            active={active && pane.shown}
            pane={pane}
            focus={pane.selected && writeIn === open}
            isOpen={isOpen}
            onOpen={(x, side) => beside(open, chatPane(x), side)}
            onFile={(f, side) => {
              if (f) setFiles((m) => ({ ...m, [id]: f }))
              beside(open, filesPane(id), side)
            }}
            onNewChat={(side) =>
              void onNewChat(topic).then((made) => {
                if (made) beside(open, chatPane(made), side)
              })
            }
            onWrite={() => (setWriteIn(open), select(open))}
            onClose={() => close(open)}
            onDeleted={() => close(open)}
            onChanged={reload}
          />
        )
      }}
    </PaneGrid>
  )
}
