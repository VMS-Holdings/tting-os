// 대화칸: 기록만 그린다. 할 일 대화 · 자유 대화 · Run 작업대가 같이 쓴다. 입력은 작업대 칸 아래 입력(RoomComposer)이나 셸의 떠 있는 입력(일반 대화)이 맡는다
import { cn, EmptyState, ErrorLine, ScrollArea, SkeletonList } from '@tting-task-manager/ui'
import { MessagesSquare } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { InterruptedCard } from './InterruptedCard'
import type { Made } from './blocks'
import { Transcript } from './Transcript'
import { useFollow } from './useFollow'
import type { SessionView } from './useSession'
import type { Message } from '../../api-types'

export function ChatPane<T extends Made>({
  session,
  view,
  answerer,
  live = false,
  highlightSeq,
  emptyTitle,
  after,
  docked,
  outputs,
  renderOutput,
  afterSteps,
  openInApp,
}: {
  session: string | null
  view: SessionView
  /** 답한 쪽의 이름. 비우면 앱 이름 */
  answerer?: string
  /** Run 이 살아 있다 */
  live?: boolean
  highlightSeq?: number
  emptyTitle?: string
  /** 기록 끝에 잇는 것 (Run 의 결과 · 질문) */
  after?: React.ReactNode
  /** 입력이 칸 아래에 붙어 있다: 떠 있는 입력만큼 비워 두지 않는다 */
  docked?: boolean
  /** 이 대화가 만든 결과물: 그 답 아래에 카드로 */
  outputs?: T[]
  renderOutput?: (p: T) => React.ReactNode
  afterSteps?: (steps: Message[]) => React.ReactNode
  /** 대화 속 파일 경로를 앱 안에서 열었으면 true */
  openInApp?: (path: string) => boolean
}) {
  const t = useT()
  const { vp, body } = useFollow(view.messages, session, highlightSeq)

  return (
    <ScrollArea className="h-full" viewportRef={vp}>
      <div ref={body} className={cn('flex flex-col gap-3 px-4 pt-4 [overflow-anchor:none]', docked ? 'pb-4' : 'pb-float-clear')}>
        {view.error ? <ErrorLine onRetry={view.reload} retryLabel={t('common.retry')}>{view.error}</ErrorLine> : null}
        {view.loading ? (
          <SkeletonList rows={3} />
        ) : session && (view.messages.length || view.live || view.busy || view.approvals.length) ? (
          <Transcript session={session} answerer={answerer} messages={view.messages} live={view.live} busy={view.busy} running={view.busy || view.running || live} approvals={view.approvals} failure={view.failure} highlightSeq={highlightSeq} onAnswered={view.reload} outputs={outputs} renderOutput={renderOutput} afterSteps={afterSteps} openInApp={openInApp} />
        ) : after ? null : (
          <EmptyState compact icon={<MessagesSquare />} title={emptyTitle ?? t('chat.empty_chat')} description={t('chat.empty_chat_hint')} />
        )}
        {session && view.session?.interrupted_at && !view.busy && !view.running ? <InterruptedCard session={session} view={view} /> : null}
        {after}
      </div>
    </ScrollArea>
  )
}
