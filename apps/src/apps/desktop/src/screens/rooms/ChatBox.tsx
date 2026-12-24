// 일반 대화 · 터미널 세션 칸 하나. 칸이 하나면 셸의 떠 있는 입력으로 말하고, 나눠 놓았으면 고른 칸 아래에 입력이 붙는다. 맡긴 일은 보기만 한다.
import { Button, type PaneControl, paneDragProps, type PaneSide, PaneHead, Tooltip } from '@tting-task-manager/ui'
import { Files, MessageSquare, Plus, SquareCheck } from 'lucide-react'
import * as React from 'react'
import type { ChatFile, Session, Topic } from '../../api-types'
import { useT } from '../../i18n'
import { FilesButton } from '../../parts/files'
import { useChatEvents } from '../../parts/live-chat'
import { type LiveKinds } from '../../parts/live'
import type { ModelCatalog } from '../../parts/models'
import { MadeCard } from '../../parts/preview/cards'
import { kindIcon } from '../../parts/preview/OutputView'
import { LiveBadge } from '../../parts/task'
import { assistantName } from '../../shell/Assistant'
import { act, useLatest } from '../../shell/data'
import { go, replace, taskRoute } from '../../shell/nav'
import { forgetChat } from '../../shell/views'
import { useSettings } from '../settings/useSettings'
import { ChatPane } from './ChatPane'
import { chatPane, filesPane } from './desk'
import { DelegateCard, delegatedBy, useNow } from './DelegateCard'
import { liveUnder } from './room-list'
import { RoomComposer } from './RoomComposer'
import { RoomHeadActions } from './RoomHead'
import { useSeen } from './seen'
import { TokenMeter } from './TokenMeter'
import { hasTokens } from './token-usage'
import { ClosePane, type SplitChoice, SplitMenu } from './SplitMenu'
import { useChatTarget, useSession } from './useSession'

/** 실행 중 표시 · 턴 수가 바뀌는 이벤트 */
export const TURN_EVENTS: ReadonlySet<string> = new Set(['turn', 'done', 'error', 'closed'])
const FILE_EVENTS: ReadonlySet<string> = new Set(['tool', 'tool_result', 'done'])
const CHOICES = 8

/** 카드로 보일 파일: 고치기만 한 코드는 파일 칸에만 있다 */
export const asCard = (f: ChatFile) => f.kind !== 'code' || f.created

export function ChatBox({
  id,
  rooms,
  topics,
  live,
  models,
  seq,
  active,
  pane,
  focus,
  isOpen,
  onOpen,
  onFile,
  onNewChat,
  onWrite,
  onClose,
  onDeleted,
  onChanged,
  tools,
}: {
  id: string
  rooms: Session[] | undefined
  topics: Topic[]
  live: LiveKinds
  models: ModelCatalog | undefined
  seq?: number
  active: boolean
  pane: PaneControl
  focus: boolean
  isOpen: (session: string) => boolean
  onOpen: (session: string, side: PaneSide) => void
  onFile: (file: string | null, side: PaneSide) => void
  onNewChat: (side: PaneSide) => void
  onWrite: () => void
  onClose: () => void
  /** 이 대화를 지웠다. 없으면 목록으로 간다 */
  onDeleted?: () => void
  onChanged: () => void
  /** 나누기 · 닫기 대신 놓는 것 (작업 현황) */
  tools?: React.ReactNode
}) {
  const t = useT()
  const { data: settings } = useSettings()
  const meta = rooms?.find((r) => r.id === id)
  const room = useLatest('chat.room', { session: id }, { active, scopes: ['chat'] })
  const s = room.data ?? meta
  // 할 일 방의 대화를 이 주소로 열었으면(옛 주소) 대화 탭의 그 방으로 옮긴다.
  // 일반 대화로 시작해 할 일이 생긴 대화는 여기 그대로 두고, 그 할 일로 가는 단추를 보인다.
  const linked = s?.id === id && s.kind === 'app' && s.from_free ? s.task_ref : null
  const taskRef = s?.id === id && s.kind === 'app' && !s.from_free ? s.task_ref : null
  React.useEffect(() => {
    if (!taskRef || !active || !pane.selected) return
    forgetChat()
    replace(taskRoute(taskRef))
  }, [taskRef, active, pane.selected])
  const view = useSession(id, active)
  const files = useLatest('chat.files', { session: id }, { active, scopes: ['chat_files'] })
  useChatEvents(id, (c) => {
    if (TURN_EVENTS.has(c.type)) room.reload()
    if (FILE_EVENTS.has(c.type)) files.reload()
  })
  useSeen(id, active)
  const parent = s?.parent_session_id ? rooms?.find((r) => r.id === s.parent_session_id) : undefined
  const viewOnly = !!s?.parent_session_id
  const title = s?.title ?? t('chat.untitled')
  const send = (text: string, sent: string[]) => act('chat.send', { session: id, text, ...(sent.length ? { files: sent } : {}) })
  const stop = () => void act('chat.stop', { session: id })
  useChatTarget(
    view,
    active && !pane.many && !viewOnly
      ? { key: `room:${id}`, label: title, placeholder: t('chat.placeholder'), session: s ?? null, models, send, stop, onModelChanged: room.reload }
      : null,
  )

  const children = React.useMemo(() => (rooms ?? []).filter((r) => r.parent_session_id === id), [rooms, id])
  const handed = React.useMemo(() => delegatedBy(view.messages, children), [view.messages, children])
  const now = useNow(active && children.length > 0)
  const side = pane.rect.w >= pane.rect.h || pane.rect.h < 401 ? 'right' : 'bottom'
  const cards = React.useMemo(() => (files.data?.items ?? []).filter(asCard), [files.data])
  const near = (rooms ?? []).filter((r) => r.id !== id && !isOpen(r.id) && (r.topic_id ?? null) === (s?.topic_id ?? null)).slice(0, CHOICES)
  const choices: SplitChoice[] = [
    { key: 'new', label: t('chat.new_chat'), icon: <Plus />, onSelect: onNewChat },
    ...(files.data?.items.length ? [{ key: 'files', label: t('chat.made_files_n', { n: files.data.items.length }), icon: <Files />, onSelect: (to: PaneSide) => onFile(null, to) }] : []),
    ...near.map((r, i) => ({ key: r.id, label: r.title ?? t('chat.untitled'), icon: <MessageSquare />, apart: i === 0, onSelect: (to: PaneSide) => onOpen(r.id, to) })),
  ]
  const turns = s ? `${s.kind === 'terminal' ? `${t('chat.terminal')} · ` : ''}${t('chat.turns', { n: s.turns })}` : ''
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PaneHead
        {...pane.grip({ title })}
        title={title}
        actions={
          s ? (
            <>
              <LiveBadge kind={view.approvals.length ? 'approval' : live.get(id)} />
              {linked ? (
                <Tooltip content={t('chat.open_task')}>
                  <Button size="sm" variant="ghost" data-testid="chat-task-link" className="max-w-60" aria-label={s.task_title || linked} onClick={() => go(taskRoute(linked))}>
                    <SquareCheck />
                    <span className="hidden truncate @lg/pane:inline">{s.task_title || linked}</span>
                  </Button>
                </Tooltip>
              ) : null}
              <span className="hidden items-center gap-1.5 text-meta text-ink2 @lg/pane:inline-flex">
                {hasTokens(s) ? (
                  <>
                    {`${turns} ·`}
                    <TokenMeter session={s} />
                    {`· $${s.cost_usd.toFixed(2)}`}
                  </>
                ) : (
                  `${turns} · $${s.cost_usd.toFixed(2)}`
                )}
              </span>
              <FilesButton session={id} active={active} />
              <RoomHeadActions
                session={s}
                topics={viewOnly ? undefined : topics}
                deletable
                onDeleted={onDeleted}
                onChanged={() => {
                  room.reload()
                  onChanged()
                }}
              />
              {tools ?? <SplitMenu side={side} choices={choices} />}
              {pane.many && !tools ? <ClosePane onClose={onClose} /> : null}
            </>
          ) : undefined
        }
      />
      <div className="mx-auto min-h-0 w-full max-w-page flex-1">
        <ChatPane
          session={id}
          view={view}
          answerer={s?.assistant ? assistantName(settings) : undefined}
          highlightSeq={seq}
          docked={pane.many || viewOnly}
          outputs={cards}
          renderOutput={(f) => <MadeCard file={f} icon={kindIcon(f.kind)} onOpen={() => onFile(f.id, 'right')} drag={tools ? undefined : paneDragProps(filesPane(id), { title: f.name, hint: t('chat.pane_drag_open'), detail: f.id })} />}
          openInApp={(path) => {
            const made = files.data?.items.find((f) => f.path === path && f.exists && f.kind !== 'other')
            if (made) onFile(made.id, 'right')
            return !!made
          }}
          afterSteps={(steps) => {
            const made = steps.flatMap((m) => handed.get(m.seq) ?? [])
            return made.length ? <DelegateCard items={made} live={(x) => liveUnder(rooms ?? [], live, x)} now={now} isOpen={isOpen} onOpen={(x) => onOpen(x, side)} dragOf={tools ? undefined : (x) => paneDragProps(chatPane(x.id), { title: x.title ?? t('chat.untitled'), hint: t('chat.pane_drag_open') })} /> : null
          }}
        />
      </div>
      {viewOnly ? (
        <div className="flex shrink-0 justify-center px-3 py-2">
          <Button size="sm" variant="ghost" onClick={() => parent && onOpen(parent.id, 'left')} disabled={!parent}>
            {t('chat.view_only')}
          </Button>
        </div>
      ) : pane.many ? (
        pane.selected ? (
          <RoomComposer
            data-testid="pane-composer"
            draft={`room:${id}`}
            view={view}
            active={active}
            focus={focus}
            placeholder={t('chat.send_to', { name: title })}
            send={send}
            stop={stop}
            model={{ value: s?.model ?? null, area: s?.task_id ? 'task_chat' : 'chat', turns: s?.turns, onChange: (m) => void act('chat.set_model', { session: id, model: m }).then((r) => r && room.reload()) }}
          />
        ) : (
          <div className="flex shrink-0 justify-center px-3 py-2">
            <Button size="sm" variant="ghost" onClick={onWrite}>
              {t('chat.write_here')}
            </Button>
          </div>
        )
      ) : null}
    </div>
  )
}
