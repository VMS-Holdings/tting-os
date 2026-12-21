// 대화칸: 기록만 그린다. 할 일 대화 · 자유 대화 · Run 작업대가 같이 쓴다. 입력은 작업대 칸 아래 입력(RoomComposer)이나 셸의 떠 있는 입력(일반 대화)이 맡는다
import { cn, EmptyState, ErrorLine, ScrollArea, SkeletonList } from '@tting-task-manager/ui'
import { MessagesSquare } from 'lucide-react'
import * as React from 'react'
import type { Preview } from '../../api-types'
import { useT } from '../../i18n'
import { Transcript } from './Transcript'
import type { SessionView } from './useSession'

export function ChatPane({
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
  outputs?: Preview[]
  renderOutput?: (p: Preview) => React.ReactNode
}) {
  const t = useT()
  const vp = React.useRef<HTMLDivElement>(null)
  const body = React.useRef<HTMLDivElement>(null)
  /** 맨 아래를 보고 있다: 글이 늘면(승인 카드 · 일할 곳이 늦게 그려질 때도) 따라 내려간다 */
  const pinned = React.useRef(true)
  const count = view.messages.length + view.live.length
  React.useEffect(() => {
    if (highlightSeq) return
    const el = vp.current
    pinned.current = true
    if (el) el.scrollTop = el.scrollHeight
  }, [count, session, highlightSeq])
  React.useEffect(() => {
    const el = vp.current
    const inner = body.current
    if (highlightSeq || !el || !inner) return
    // 위로 올렸을 때만 푼다. 글이 늘어난 뒤에 늦게 오는 scroll 이벤트가 고정을 풀면 승인 카드가 화면 밖에 남는다
    let last = el.scrollTop
    const onScroll = () => {
      if (el.scrollHeight - el.scrollTop - el.clientHeight < 48) pinned.current = true
      else if (el.scrollTop < last) pinned.current = false
      last = el.scrollTop
    }
    const grow = new ResizeObserver(() => {
      if (pinned.current) el.scrollTop = el.scrollHeight
    })
    grow.observe(inner)
    el.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      grow.disconnect()
      el.removeEventListener('scroll', onScroll)
    }
  }, [highlightSeq])

  return (
    <ScrollArea className="h-full" viewportRef={vp}>
      <div ref={body} className={cn('flex flex-col gap-3 px-4 pt-4', docked ? 'pb-4' : 'pb-float-clear')}>
        {view.error ? <ErrorLine onRetry={view.reload} retryLabel={t('common.retry')}>{view.error}</ErrorLine> : null}
        {view.loading ? (
          <SkeletonList rows={3} />
        ) : session && (view.messages.length || view.live || view.busy || view.approvals.length) ? (
          <Transcript session={session} answerer={answerer} messages={view.messages} live={view.live} busy={view.busy} running={view.busy || view.running || live} approvals={view.approvals} failure={view.failure} highlightSeq={highlightSeq} onAnswered={view.reload} outputs={outputs} renderOutput={renderOutput} />
        ) : after ? null : (
          <EmptyState compact icon={<MessagesSquare />} title={emptyTitle ?? t('chat.empty_chat')} description={t('chat.empty_chat_hint')} />
        )}
        {after}
      </div>
    </ScrollArea>
  )
}
