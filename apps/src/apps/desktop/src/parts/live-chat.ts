import type { ChatEvent } from '../api-types'
import { useServerEvent } from '../shell/data'

/** 대화 하나의 흐름 이벤트(text · tool · done · error …)만 받는다 */
export function useChatEvents(session: string | null | undefined, handler: (c: ChatEvent) => void): void {
  useServerEvent((e) => {
    if (e.kind === 'chat' && session && e.data.sessionId === session) handler(e.data)
  })
}
