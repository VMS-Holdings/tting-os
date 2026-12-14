// 가벼운 대화 (Today 시트 · ⌥Space 패널): 첫 말에 방을 만들고, 흐르는 대답을 붙이고, 턴이 끝나면 저장된 말로 맞춘다
import * as React from 'react'
import type { ChatEvent, Session } from '../api-types'
import { act, useLatest, useServerEvent } from '../shell/data'

interface ChatLine {
  role: 'user' | 'assistant'
  text: string
}

/** 대화 하나의 흐름 이벤트(text · tool · done · error …)만 받는다 */
export function useChatEvents(session: string | null | undefined, handler: (c: ChatEvent) => void): void {
  useServerEvent((e) => {
    if (e.kind === 'chat' && session && e.data.sessionId === session) handler(e.data)
  })
}

const isChatRole = (r: string): r is ChatLine['role'] => r === 'user' || r === 'assistant'

export function useLiveChat(model?: string) {
  const [session, setSession] = React.useState<Session | null>(null)
  const [lines, setLines] = React.useState<ChatLine[]>([])
  const [busy, setBusy] = React.useState(false)
  // 첫 턴이 끝난 뒤부터 저장된 말을 읽는다 (흐르는 대답을 덮지 않게)
  const [turned, setTurned] = React.useState(false)
  const saved = useLatest('chat.messages', { session: session?.id ?? '', limit: 50 }, { skip: !session || !turned })

  React.useEffect(() => {
    const got = (saved.data?.items ?? []).flatMap((m) => (isChatRole(m.role) ? [{ role: m.role, text: m.text ?? '' }] : []))
    if (got.length) setLines(got)
  }, [saved.data])

  useChatEvents(session?.id, (c) => {
    if (c.type === 'text')
      setLines((l) => {
        const last = l[l.length - 1]
        return last?.role === 'assistant' ? [...l.slice(0, -1), { role: 'assistant', text: last.text + c.text }] : [...l, { role: 'assistant', text: c.text }]
      })
    if (c.type === 'done' || c.type === 'error' || c.type === 'closed') {
      setBusy(false)
      if (turned) saved.reload()
      else setTurned(true)
    }
  })

  const send = async (text: string) => {
    setLines((l) => [...l, { role: 'user', text }])
    setBusy(true)
    let s = session
    if (!s) {
      s = (await act('chat.create', { model, title: text.slice(0, 40) })) ?? null
      if (!s) return setBusy(false)
      setSession(s)
    }
    if ((await act('chat.send', { session: s.id, text })) === undefined) setBusy(false)
  }

  const stop = session ? () => void act('chat.stop', { session: session.id }).then(() => setBusy(false)) : undefined

  return { session, lines, busy, send, stop }
}
