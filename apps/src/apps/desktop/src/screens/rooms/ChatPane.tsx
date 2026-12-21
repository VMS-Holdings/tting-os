// 대화칸: 기록만 그린다. 할 일 대화 · 자유 대화 · Run 작업대가 같이 쓴다. 입력은 작업대 칸 아래 입력(RoomComposer)이나 셸의 떠 있는 입력(일반 대화)이 맡는다
import { cn, EmptyState, ErrorLine, ScrollArea, SkeletonList } from '@tting-task-manager/ui'
import { MessagesSquare } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { InterruptedCard } from './InterruptedCard'
import { autoOf, type Made } from './blocks'
import { atBottom, holdPlace, type Place, placeShown, shapeOf, stillFollows } from './follow'
import { Transcript } from './Transcript'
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
  const vp = React.useRef<HTMLDivElement>(null)
  const body = React.useRef<HTMLDivElement>(null)
  /** 맨 아래를 보고 있다: 글이 늘면(승인 카드 · 일할 곳이 늦게 그려질 때도) 따라 내려간다 */
  const pinned = React.useRef(true)
  /** 위로 올려 읽는 자리: 위쪽 높이가 바뀌면 그만큼 스크롤을 옮긴다 */
  const reading = React.useRef<Place | null>(null)
  /** 여기서 맞춘 스크롤. 이 자리의 scroll 이벤트는 내가 움직인 것이 아니다 */
  const held = React.useRef(-1)
  const settle = React.useCallback(() => {
    const el = vp.current
    const inner = body.current
    if (!el || !inner) return
    if (pinned.current) {
      el.scrollTop = el.scrollHeight
      return
    }
    reading.current = holdPlace(el, inner, reading.current)
    held.current = el.scrollTop
  }, [])
  /** 내가 보낸 마지막 말. 새로 보내거나 다른 대화를 열면 맨 아래로 간다 */
  const mine = view.messages.findLast((m) => m.role === 'user' && !autoOf(m))?.seq
  const found = React.useRef<number | undefined>(undefined)
  React.useLayoutEffect(() => {
    const was = found.current
    found.current = highlightSeq
    // 찾아온 자리를 읽다가 다른 칸을 골랐다: 그 자리에 둔다
    pinned.current = !highlightSeq && (!was || !vp.current || atBottom(shapeOf(vp.current)))
  }, [mine, session, highlightSeq])
  // 그린 것이 화면에 나오기 전에 맞춘다
  React.useLayoutEffect(settle)
  React.useEffect(() => {
    const el = vp.current
    const inner = body.current
    if (!el || !inner) return
    let last = shapeOf(el)
    const onScroll = () => {
      const now = shapeOf(el)
      pinned.current = !highlightSeq && stillFollows(pinned.current, last, now)
      last = now
      if (pinned.current) reading.current = null
      else if (!reading.current || el.scrollTop !== held.current) reading.current = placeShown(el, inner)
    }
    const grow = new ResizeObserver(settle)
    grow.observe(inner)
    // 칸을 나누거나 경계를 끌어 높이가 줄 때도 맨 아래를 지킨다
    grow.observe(el)
    el.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      grow.disconnect()
      el.removeEventListener('scroll', onScroll)
    }
  }, [highlightSeq, settle])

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
