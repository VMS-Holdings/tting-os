// 할 일 작업대: 왼쪽 머리 · 할 일 대화(칸 아래 입력), 오른쪽 Run 목록. Run 을 고르면 오른쪽이 Run 작업대로 펼쳐진다
import { PaneHead, ResizeHandle, Split, SplitPanel } from '@tting-os/ui'
import * as React from 'react'
import type { LiveKind } from '../../api-types'
import { useT } from '../../i18n'
import { changesLive } from '../../parts/live'
import { act, useLatest, useServerEvent } from '../../shell/data'
import { ChatPane } from './ChatPane'
import { RunBench } from './RunBench'
import { RunList } from './RunList'
import { RoomComposer } from './RoomComposer'
import { RoomHeadActions } from './RoomHead'
import { TaskHead } from './TaskHead'
import { useSession } from './useSession'

const HEAD_HEIGHT = 184
const HEAD_MIN = 112

export function TaskBench({ taskRef, live, runId, seq, active }: { taskRef: string; live?: LiveKind; runId?: string; seq?: number; active: boolean }) {
  const t = useT()
  const detail = useLatest('app.item', { ref: taskRef }, { active, scopes: ['tasks'] })
  const runs = useLatest('runs.list', { task: taskRef }, { active, scopes: ['runs'] })
  const rooms = useLatest('chat.rooms', { task: taskRef }, { active, scopes: ['chat'] })
  const agents = useLatest('agents.overview', {}, { active })
  const room = rooms.data?.items.find((s) => s.kind === 'app') ?? null
  const view = useSession(room?.id, active)
  /** 대화가 아직 없을 때 첫 메시지를 받을 모델 */
  const [picked, setPicked] = React.useState<string | null>(null)

  useServerEvent((e) => {
    // Run 의 도구 승인은 대화 이벤트로 온다
    if (e.kind === 'chat' && changesLive(e) && runs.data?.items.some((r) => r.session_id === e.data.sessionId)) runs.reload()
    if (e.kind !== 'run' || e.data.task !== taskRef) return
    runs.reload()
    detail.reload()
  })

  const send = async (text: string, files: string[]) => {
    // 방 목록이 오기 전에 보내면 먼저 물어본다: 같은 할 일에 대화가 둘 생기지 않는다
    const known = rooms.data ?? (await act('chat.rooms', { task: taskRef }))
    if (!known) return undefined
    let id = known.items.find((s) => s.kind === 'app')?.id
    if (!id) {
      const s = await act('chat.create', { task: taskRef, model: picked ?? agents.data?.system_models.conversation })
      if (!s) return undefined
      id = s.id
      rooms.reload()
    }
    return act('chat.send', { session: id, text, ...(files.length ? { files } : {}) })
  }


  const run = runId ? runs.data?.items.find((r) => r.id === runId) : undefined
  const expanded = !!run

  const left = (
    <Split orientation="vertical" className="h-full" storageKey="taskbench-left">
      <SplitPanel id="head" defaultSize={HEAD_HEIGHT} minSize={HEAD_MIN} groupResizeBehavior="preserve-pixel-size">
        <TaskHead detail={detail.data} live={live} error={detail.error} reload={detail.reload} compact={expanded} />
      </SplitPanel>
      <ResizeHandle label={t('chat.resize')} />
      <SplitPanel id="chat" minSize={200}>
        <div className="flex h-full min-h-0 flex-col">
          <PaneHead title={t('chat.task_chat')} actions={room ? <RoomHeadActions session={room} /> : undefined} />
          <div className="min-h-0 flex-1">
            <ChatPane session={room?.id ?? null} view={view} emptyTitle={t('chat.task_chat_empty')} highlightSeq={seq} docked />
          </div>
          <RoomComposer
            data-testid="task-composer"
            draft={`task:${taskRef}`}
            view={view}
            active={active}
            placeholder={t('chat.task_chat_placeholder')}
            send={send}
            stop={room ? () => void act('chat.stop', { session: room.id }) : undefined}
            model={
              room
                ? { value: room.model, turns: room.turns, onChange: (m) => void act('chat.set_model', { session: room.id, model: m }).then((r) => r && rooms.reload()) }
                : { value: picked, onChange: setPicked }
            }
          />
        </div>
      </SplitPanel>
    </Split>
  )

  return (
    <Split key={expanded ? 'run' : 'list'} orientation="horizontal" className="h-full" storageKey={expanded ? 'taskbench-run' : 'taskbench'}>
      <SplitPanel id="left" minSize={expanded ? 280 : 360} maxSize={expanded ? 900 : undefined} defaultSize={expanded ? 380 : undefined} groupResizeBehavior={expanded ? 'preserve-pixel-size' : undefined}>
        {left}
      </SplitPanel>
      <ResizeHandle label={t('chat.resize')} />
      <SplitPanel
        id="right"
        minSize={expanded ? 420 : 260}
        maxSize={expanded ? undefined : 900}
        defaultSize={expanded ? undefined : 340}
        groupResizeBehavior={expanded ? undefined : 'preserve-pixel-size'}
      >
        {run ? (
          <RunBench key={run.id} taskRef={taskRef} runs={runs.data?.items ?? []} run={run} active={active} reload={runs.reload} />
        ) : (
          <RunList taskRef={taskRef} runs={runs.data?.items} loading={runs.loading} selected={runId} active={active} onStarted={runs.reload} />
        )}
      </SplitPanel>
    </Split>
  )
}
