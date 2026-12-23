// 대화의 읽음: 방을 열면 그때까지 온 답은 읽은 것이다 (`chat.seen`). 안 읽은 답은 `runs.live` 의 「답 옴」으로 보인다.
import * as React from 'react'
import { call } from '../../api'
import { markSeeing } from '../../parts/live'
import { useChatEvents } from '../../parts/live-chat'

/** 남기지 못해도 화면을 막지 않는다: 표시가 남아 있다가 다음에 방을 열 때 다시 남긴다 */
const seen = (session: string) => void call('chat.seen', { session }).catch(() => {})

/**
 * 대화가 화면에 보이는 동안(`seeing`) 읽음을 남긴다: 보이기 시작할 때 한 번, 보고 있는 동안 답이 끝날 때마다.
 * 가려져 있는 동안 끝난 답은 다시 보일 때 읽음이 된다.
 */
export function useSeen(session: string | null | undefined, seeing: boolean): void {
  React.useEffect(() => {
    if (!session || !seeing) return
    seen(session)
    // side navigation 의 수가 읽음이 서버에 닿기 전에 잠깐 오르지 않게, 보고 있는 대화를 알려 둔다
    return markSeeing(session)
  }, [session, seeing])
  useChatEvents(session, (c) => {
    if (session && seeing && c.type === 'done') seen(session)
  })
}
