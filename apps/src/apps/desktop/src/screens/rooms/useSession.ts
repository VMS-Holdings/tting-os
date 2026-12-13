// 대화 하나의 메시지 + 실시간 흐름 (ChatEvent)
import * as React from 'react'
import { onServerEvent } from '../../api'
import type { Message } from '../../api-types'
import { useLatest } from '../../shell/data'

/** 이벤트가 몰릴 때 메시지를 한 번만 다시 읽도록 기다리는 시간 */
const RELOAD_DELAY_MS = 120

export interface SessionView {
  messages: Message[]
  /** 아직 끝나지 않은 대답 글 */
  live: string
  busy: boolean
  /** 이번 턴 오류 (error 이벤트) */
  failure: string | null
  setBusy: (b: boolean) => void
  loading: boolean
  error: string | null
  reload: () => void
}

export function useSession(session: string | null | undefined, active: boolean): SessionView {
  const q = useLatest('chat.messages', { session: session ?? '' }, { active, skip: !session })
  const [live, setLive] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const [failure, setFailure] = React.useState<string | null>(null)
  const reloadRef = React.useRef(q.reload)
  reloadRef.current = q.reload

  React.useEffect(() => {
    setLive('')
    setBusy(false)
    setFailure(null)
  }, [session])

  React.useEffect(() => {
    if (!session) return
    let timer: ReturnType<typeof setTimeout> | null = null
    const soon = () => {
      if (timer) clearTimeout(timer)
      timer = setTimeout(() => reloadRef.current(), RELOAD_DELAY_MS)
    }
    const off = onServerEvent((e) => {
      if (e.kind !== 'chat' || e.data.sessionId !== session) return
      const c = e.data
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
    return () => {
      off()
      if (timer) clearTimeout(timer)
    }
  }, [session])

  return { messages: q.data?.items ?? [], live, busy, failure, setBusy, loading: q.loading && !q.data, error: q.error, reload: q.reload }
}
