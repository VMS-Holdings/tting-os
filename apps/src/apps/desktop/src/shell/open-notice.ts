// 알림 하나를 여는 길은 이것 하나: 종의 줄 · 토스트 · OS 알림이 같은 화면으로 가고 읽음이 된다.
import { act } from './data'
import { fromTarget, go } from './nav'

export interface NoticeTarget {
  id?: string | null
  route?: unknown
  read?: boolean
}

export function openNotice(n: NoticeTarget): void {
  if (n.id && !n.read) void act('notices.read', { id: n.id })
  const to = fromTarget(n.route)
  if (to) go(to)
}
