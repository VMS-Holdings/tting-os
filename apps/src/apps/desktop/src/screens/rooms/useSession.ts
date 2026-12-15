// 대화 하나의 메시지 + 실시간 흐름 (ChatEvent)
import * as React from 'react'
import type { Approval, Message } from '../../api-types'
import { useChatEvents } from '../../parts/live-chat'
import { useLatest } from '../../shell/data'
import { debounce } from '../../shell/debounce'

/** 이벤트가 몰릴 때 메시지를 한 번만 다시 읽도록 기다리는 시간 */
const RELOAD_DELAY_MS = 120

export interface SessionView {
  messages: Message[]
  /** 아직 끝나지 않은 대답 글 */
  live: string
  busy: boolean
  /** 이번 턴 오류 (error 이벤트) */
  failure: string | null
  /** 다시 열었을 때도 아는, 서버가 본 실행 중 */
  running: boolean
  approvals: Approval[]
  setBusy: (b: boolean) => void
  loading: boolean
  error: string | null
  reload: () => void
}

export function useSession(session: string | null | undefined, active: boolean): SessionView {
  const q = useLatest('chat.messages', { session: session ?? '' }, { active, skip: !session })
  const room = useLatest('chat.room', { session: session ?? '' }, { active, skip: !session })
  const [live, setLive] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const [failure, setFailure] = React.useState<string | null>(null)
  const reloadRef = React.useRef(q.reload)
  reloadRef.current = q.reload
  const soon = React.useMemo(() => debounce(() => reloadRef.current(), RELOAD_DELAY_MS), [])

  React.useEffect(() => {
    setLive('')
    setBusy(false)
    setFailure(null)
    return () => soon.cancel()
  }, [session, soon])

  useChatEvents(session, (c) => {
    if (c.type === 'approval' || c.type === 'approval_answered' || c.type === 'done' || c.type === 'closed') room.reload()
    if (c.type === 'error') setFailure(c.message)
    if (c.type === 'turn' || c.type === 'tool') setFailure(null)
    if (c.type === 'text') {
      setBusy(true)
      setLive((s) => s + c.text)
    } else if (c.type === 'done' || c.type === 'error' || c.type === 'closed') {
      setBusy(false)
      setLive('')
      soon()
    } else {
      if (c.type === 'tool') setBusy(true)
      soon()
    }
  })

  const own = room.data?.id === session ? room.data : undefined
  return { messages: q.data?.items ?? [], live, busy, running: !!own?.busy, approvals: own?.approvals ?? [], failure, setBusy, loading: q.loading && !q.data, error: q.error, reload: q.reload }
}
