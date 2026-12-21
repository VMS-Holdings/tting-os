// 할 일의 머리와 할 일 대화(칸 아래 입력). 대화 탭의 작업대 왼쪽과 작업 현황의 오른쪽이 같이 쓴다
import { type PaneDragProps, PaneHead, ResizeHandle, Split, SplitPanel } from '@tting-task-manager/ui'
import * as React from 'react'
import type { LiveKind, Preview, Run } from '../../api-types'
import { useT } from '../../i18n'
import { changesLive } from '../../parts/live'
import { OutputCard } from '../../parts/preview/cards'
import { kindIcon } from '../../parts/preview/OutputView'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { ChatPane } from './ChatPane'
import { RoomComposer } from './RoomComposer'
import { RoomHeadActions } from './RoomHead'
import { TaskHead } from './TaskHead'
import { useSeen } from './seen'
import { useSession } from './useSession'

const HEAD_HEIGHT = 184
const HEAD_MIN = 112

/** 할 일 방의 자료: 할 일 · Run · 결과물. Run 이 바뀌면 함께 다시 읽는다 */
export function useTaskRoom(taskRef: string, active: boolean) {
  const detail = useLatest('app.item', { ref: taskRef }, { active, scopes: ['tasks'] })
  const runs = useLatest('runs.list', { task: taskRef }, { active, scopes: ['runs'] })
  const outputs = useLatest('preview.list', { task: taskRef }, { active, scopes: ['previews'] })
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
  useSeen(room?.id, seen)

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
    <Split orientation="vertical" className="h-full" storageKey="taskbench-left">
      <SplitPanel id="head" defaultSize={HEAD_HEIGHT} minSize={HEAD_MIN} groupResizeBehavior="preserve-pixel-size">
        <TaskHead detail={detail.data} live={live} waits={waits} error={detail.error} reload={detail.reload} compact={compact} outputs={outputs.length ? { n: outputs.length, open: () => onOutput(outputs[0]!.id) } : undefined} />
      </SplitPanel>
      <ResizeHandle label={t('chat.resize')} />
      <SplitPanel id="chat" minSize={200}>
        <div className="flex h-full min-h-0 flex-col">
          <PaneHead
            title={t('chat.task_chat')}
            actions={
              <>
                {room ? <RoomHeadActions session={room} /> : null}
                {tools}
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
  )
}

/** 결과물이 없는 동안의 빈 목록 (그릴 때마다 새 배열이 되지 않게) */
export const NO_OUTPUTS: Preview[] = []
export const NO_RUNS: Run[] = []
