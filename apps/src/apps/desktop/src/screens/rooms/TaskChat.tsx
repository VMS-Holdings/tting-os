// 할 일의 머리와 할 일 대화(칸 아래 입력). 대화는 할 일마다 숨길 수 있다. 대화 탭의 작업대 왼쪽과 작업 현황의 오른쪽이 같이 쓴다
import { Button, IconButton, type PaneDragProps, PaneHead, ResizeHandle, Split, SplitPanel, type SplitPanelHandle } from '@tting-task-manager/ui'
import { PanelBottomClose, PanelBottomOpen } from 'lucide-react'
import * as React from 'react'
import type { LiveKind, Preview, Run } from '../../api-types'
import { useT } from '../../i18n'
import { changesLive } from '../../parts/live'
import { OutputCard } from '../../parts/preview/cards'
import { kindIcon } from '../../parts/preview/OutputView'
import { useStored } from '../../parts/stored'
import { LiveBadge } from '../../parts/task'
import { call } from '../../api'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { ChatPane } from './ChatPane'
import { RoomComposer } from './RoomComposer'
import { RoomHeadActions } from './RoomHead'
import { TaskHead } from './TaskHead'
import { useSeen } from './seen'
import { chatNews, hideChat, useChatHidden } from './task-chat-hidden'
import { CHAT_MIN, HEAD_MIN, headHeight } from './task-head-size'
import { TokenMeter } from './TokenMeter'
import { useSession } from './useSession'

/** 할 일을 읽기 전의 높이 (px) */
const HEAD_FIRST = 184

/** 할 일 방의 자료: 할 일 · Run · 결과물. Run 이 바뀌면 함께 다시 읽는다 */
export function useTaskRoom(taskRef: string, active: boolean) {
  const detail = useLatest('app.item', { ref: taskRef }, { active, scopes: ['tasks'] })
  const runs = useLatest('runs.list', { task: taskRef }, { active, scopes: ['runs'] })
  const outputs = useLatest('preview.list', { task: taskRef }, { active, scopes: ['previews'] })
  // 할 일을 열 때 이 할 일의 Run 이 낸 PR 상태를 다시 읽는다. 바뀌면 서버가 Run 목록을 다시 읽게 한다. 못 읽어도 알리지 않는다
  React.useEffect(() => {
    if (active) void call('runs.read_prs', { task: taskRef }).catch(() => undefined)
  }, [taskRef, active])
  useServerEvent((e) => {
    // Run 의 도구 승인은 대화 이벤트로 온다
    if (e.kind === 'chat' && changesLive(e) && runs.data?.items.some((r) => r.session_id === e.data.sessionId)) runs.reload()
    if (e.kind !== 'run' || e.data.task !== taskRef) return
    runs.reload()
    detail.reload()
    outputs.reload()
  })
  return { detail, runs, outputs }
}

export function TaskChat({
  taskRef,
  detail,
  outputs,
  live,
  waits,
  seq,
  active,
  seen,
  compact,
  onOutput,
  outputDrag,
  tools,
}: {
  taskRef: string
  detail: ReturnType<typeof useTaskRoom>['detail']
  outputs: Preview[]
  live?: LiveKind
  /** 승인 · 결과 확인을 기다린다 */
  waits?: boolean
  seq?: number
  active: boolean
  /** 대화가 화면에 보인다 (보는 답은 읽은 것이다) */
  seen: boolean
  compact?: boolean
  onOutput: (id: string) => void
  /** 결과물 카드를 끌어 칸에 놓으면 거기에 열린다 */
  outputDrag?: (p: Preview) => PaneDragProps
  tools?: React.ReactNode
}) {
  const t = useT()
  const rooms = useLatest('chat.rooms', { task: taskRef }, { active, scopes: ['chat'] })
  const room = rooms.data?.items.find((s) => s.kind === 'app') ?? null
  const view = useSession(room?.id, active)
  /** 대화가 아직 없을 때 첫 메시지를 받을 모델 */
  const [picked, setPicked] = React.useState<string | null>(null)
  // 메시지를 가리키는 주소로 왔으면 숨긴 대화도 보인다. 그 주소에서 다시 숨길 수 있다
  const hidden = useChatHidden(taskRef)
  const [passed, setPassed] = React.useState<number>()
  const sought = seq !== undefined && seq !== passed
  const shown = !hidden || sought
  React.useEffect(() => {
    if (sought) hideChat(taskRef, false)
  }, [sought, taskRef])
  const hide = (on: boolean) => {
    setPassed(seq)
    hideChat(taskRef, on)
  }
  useSeen(room?.id, seen && shown)
  const news = chatNews({ approvals: view.approvals.length, busy: view.busy || view.running, unread: !!view.session?.unread })

  // 할 일 칸의 높이: 글에 맞추다가, 경계를 끌면 그 크기를 지킨다
  const box = React.useRef<HTMLDivElement>(null)
  const head = React.useRef<SplitPanelHandle>(null)
  const content = React.useRef(HEAD_FIRST)
  const [chosen, setChosen] = useStored<number | null>('task-head-height', null)
  const [first] = React.useState(chosen ?? HEAD_FIRST)
  const fit = () => {
    const all = box.current?.clientHeight
    if (shown && all) head.current?.resize(headHeight({ content: content.current, room: all, chosen }))
  }
  const fitNow = React.useRef(fit)
  fitNow.current = fit
  // 크기를 재는 중에 크기를 바꾸면 브라우저가 관찰을 끊는다: 다음 프레임에 한다
  const frame = React.useRef(0)
  const fitSoon = () => {
    cancelAnimationFrame(frame.current)
    frame.current = requestAnimationFrame(() => fitNow.current())
  }
  React.useLayoutEffect(() => {
    const ro = new ResizeObserver(fitSoon)
    ro.observe(box.current!)
    return () => {
      ro.disconnect()
      cancelAnimationFrame(frame.current)
    }
  }, [])
  React.useLayoutEffect(() => fitNow.current(), [chosen, shown])

  const send = async (text: string, files: string[]) => {
    // 방 목록이 오기 전에 보내면 먼저 물어본다: 같은 할 일에 대화가 둘 생기지 않는다
    const known = rooms.data ?? (await act('chat.rooms', { task: taskRef }))
    if (!known) return undefined
    let id = known.items.find((s) => s.kind === 'app')?.id
    if (!id) {
      const s = await act('chat.create', { task: taskRef, model: picked ?? undefined })
      if (!s) return undefined
      id = s.id
      rooms.reload()
    }
    return act('chat.send', { session: id, text, ...(files.length ? { files } : {}) })
  }
  return (
    // 경계를 두 번 누르면 부품이 처음 크기로 돌리고 이벤트를 막는다: 다시 글에 맞춘다
    <div ref={box} className="flex h-full min-h-0 flex-col" onDoubleClick={(e) => e.defaultPrevented && setChosen(null)}>
      <Split
        orientation="vertical"
        className="flex-1"
        onLayoutChanged={(_, { isUserInteraction }) => {
          if (isUserInteraction && head.current) setChosen(Math.round(head.current.getSize().inPixels))
        }}
      >
        <SplitPanel id="head" panelRef={head} defaultSize={first} minSize={HEAD_MIN} groupResizeBehavior="preserve-pixel-size">
          <TaskHead
            detail={detail.data}
            live={live}
            waits={waits}
            error={detail.error}
            reload={detail.reload}
            compact={compact}
            outputs={outputs.length ? { n: outputs.length, open: () => onOutput(outputs[0]!.id) } : undefined}
            fill={!shown}
            onItem={(item) => {
              detail.set((d) => (d?.item.ref === item.ref ? { ...d, item } : d))
              detail.reload()
            }}
            onContent={(px) => {
              // 숨긴 동안에는 설명이 칸 끝까지 늘어나 있다
              if (shown) content.current = px
              fitSoon()
            }}
          />
        </SplitPanel>
        <ResizeHandle label={t('chat.resize')} hidden={!shown} />
        <SplitPanel id="chat" hidden={!shown} minSize={CHAT_MIN}>
          <div className="flex h-full min-h-0 flex-col">
            <PaneHead
              title={t('chat.task_chat')}
              actions={
                <>
                  {room ? <TokenMeter session={view.session ?? room} name={t('chat.task_chat')} /> : null}
                  {room ? <RoomHeadActions session={room} /> : null}
                  {shown ? tools : null}
                  <IconButton size="sm" label={t('chat.chat_hide')} onClick={() => hide(true)} data-testid="chat-hide">
                    <PanelBottomClose />
                  </IconButton>
                </>
              }
            />
            <div className="min-h-0 flex-1">
              <ChatPane
                session={room?.id ?? null}
                view={view}
                emptyTitle={t('chat.task_chat_empty')}
                highlightSeq={seq}
                docked
                outputs={room ? outputs.filter((p) => p.session_id === room.id) : []}
                renderOutput={(p) => <OutputCard preview={p} icon={kindIcon(p.kind)} onOpen={() => onOutput(p.id)} drag={outputDrag?.(p)} />}
              />
            </div>
            <RoomComposer
              data-testid="task-composer"
              draft={`task:${taskRef}`}
              view={view}
              active={active}
              placeholder={t('chat.task_chat_placeholder')}
              send={send}
              comments={{ task: taskRef, to: 'chat' }}
              stop={room ? () => void act('chat.stop', { session: room.id }) : undefined}
              model={
                room
                  ? { value: room.model, area: 'task_chat', turns: room.turns, onChange: (m) => void act('chat.set_model', { session: room.id, model: m }).then((r) => r && rooms.reload()) }
                  : { value: picked, area: 'task_chat', onChange: setPicked }
              }
            />
          </div>
        </SplitPanel>
      </Split>
      {shown ? null : (
        <PaneHead
          data-testid="chat-bar"
          className="@container border-t border-b-0"
          title={t('chat.task_chat')}
          leading={<LiveBadge kind={news} className="order-last" />}
          actions={
            <>
              {tools}
              <Button size="sm" onClick={() => hide(false)} title={t('chat.chat_show')} data-testid="chat-show">
                <PanelBottomOpen />
                {/* 좁은 칸에서는 표시가 먼저다 */}
                <span className={news ? '@max-md:sr-only' : undefined}>{t('chat.chat_show')}</span>
              </Button>
            </>
          }
        />
      )}
    </div>
  )
}

/** 결과물이 없는 동안의 빈 목록 (그릴 때마다 새 배열이 되지 않게) */
export const NO_OUTPUTS: Preview[] = []
export const NO_RUNS: Run[] = []
