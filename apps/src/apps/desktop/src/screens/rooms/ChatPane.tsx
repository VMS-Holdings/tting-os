// 대화칸: 기록 + 입력칸 (+ 모델 피커). Task Chat · 자유 대화 · Run 작업대가 같이 쓴다.
// 방의 대화(`target`)는 입력칸을 그리지 않고 셸의 떠 있는 입력에 「보낼 곳」으로 알린다. Run 작업대는 제자리에 그린다.
import { cn, Composer, EmptyState, ErrorLine, ModelPicker, ScrollArea, SkeletonList } from '@tting-os/ui'
import { MessagesSquare } from 'lucide-react'
import * as React from 'react'
import type { Session } from '../../api-types'
import { useT } from '../../i18n'
import { useDraft } from '../../parts/draft'
import { act } from '../../shell/data'
import { FloatHost, useRoomTarget } from '../../shell/float'
import { modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { Transcript } from './Transcript'
import type { SessionView } from './useSession'

export function ChatPane({
  draftKey,
  session,
  view,
  onSend,
  onStop,
  live = false,
  models,
  meta,
  placeholder,
  highlightSeq,
  emptyTitle,
  top,
  target,
  active = true,
  onModelChanged,
}: {
  /** 보낼 곳의 이름 (방의 대화). 주면 셸의 떠 있는 입력이 이 방에 보낸다 */
  target?: string
  /** 보이는 화면인지 (숨은 화면의 방은 보낼 곳이 아니다) */
  active?: boolean
  /** 보내지 않은 글을 남겨 둘 자리 (방 · Run 마다 하나) */
  draftKey: string
  session: string | null
  view: SessionView
  /** `files`: 함께 보낼 첨부의 id (방의 대화만) */
  onSend: (text: string, files: string[]) => Promise<unknown>
  onStop?: () => void
  /** Run 이 살아 있다 */
  live?: boolean
  /** 모델 피커 (Run 은 없음) */
  models?: string[]
  meta?: Session | null
  placeholder: string
  highlightSeq?: number
  emptyTitle?: string
  top?: React.ReactNode
  onModelChanged?: () => void
}) {
  const t = useT()
  const [text, setText] = useDraft(draftKey)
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

  const deliver = async (q: string, files: string[] = []) => {
    view.setBusy(true)
    const r = await onSend(q, files)
    if (r === undefined) view.setBusy(false)
    view.reload()
    return r !== undefined
  }
  const send = async () => {
    const q = text.trim()
    if (!q) return
    setText('')
    if (!(await deliver(q))) setText(q)
  }
  const floating = React.useContext(FloatHost) && target !== undefined
  useRoomTarget(
    floating && active
      ? { key: draftKey, label: target, placeholder, busy: view.busy, session: meta ?? null, models, send: deliver, stop: onStop, onModelChanged }
      : null,
  )

  return (
    <div className="flex h-full min-h-0 flex-col">
      <ScrollArea className="flex-1" viewportRef={vp}>
        <div ref={body} className={cn('px-4 pt-4', floating ? 'pb-float-clear' : 'pb-4')}>
          {view.error ? <ErrorLine onRetry={view.reload} retryLabel={t('common.retry')}>{view.error}</ErrorLine> : null}
          {view.loading ? (
            <SkeletonList rows={3} />
          ) : session && (view.messages.length || view.live || view.busy || view.approvals.length) ? (
            <Transcript session={session} messages={view.messages} live={view.live} busy={view.busy} running={view.busy || view.running || live} approvals={view.approvals} failure={view.failure} highlightSeq={highlightSeq} onAnswered={view.reload} />
          ) : (
            <EmptyState compact icon={<MessagesSquare />} title={emptyTitle ?? t('chat.empty_chat')} description={t('chat.empty_chat_hint')} />
          )}
        </div>
      </ScrollArea>
      {floating ? null : (
        <div className="flex min-h-0 flex-col px-4 pb-4">
          <Composer
            value={text}
            onChange={setText}
            onSubmit={() => void send()}
            busy={view.busy}
            onStop={onStop}
            placeholder={placeholder}
            top={top}
            labels={{ send: t('chat.send'), stop: t('chat.stop') }}
            tools={
              models && meta ? (
                <ModelPicker
                  value={meta.model ?? undefined}
                  models={modelOptions(withCurrent(models, meta.model))}
                  turns={meta.turns}
                  labels={pickerLabels(t('common.model'), t('chat.engine_locked'))}
                  aria-label={t('common.model')}
                  onChange={(model) => void act('chat.set_model', { session: meta.id, model }).then((r) => r && onModelChanged?.())}
                />
              ) : null
            }
          />
        </div>
      )}
    </div>
  )
}
