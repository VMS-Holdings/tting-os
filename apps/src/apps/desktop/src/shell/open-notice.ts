// 알림 하나를 여는 길은 이것 하나: 종의 줄 · 토스트 · OS 알림이 같은 화면(바깥 알림은 기본 브라우저)으로 가고 읽음이 된다.
import { openUrl } from '../api'
import { act } from './data'
import { isErrorHelpAsk, openErrorHelp } from './error-help'
import { fromTarget, go } from './nav'

export interface NoticeTarget {
  id?: string | null
  route?: unknown
  read?: boolean
}

const webOf = (route: unknown): string | null => {
  const url = route && typeof route === 'object' ? (route as { url?: unknown }).url : null
  return typeof url === 'string' ? url : null
}

export const canOpen = (route: unknown): boolean => Boolean(webOf(route) ?? fromTarget(route))

export function openNotice(n: NoticeTarget): void {
  if (n.id && !n.read) void act('notices.read', { id: n.id })
  const url = webOf(n.route)
  if (url) return void openUrl(url)
  // 바탕화면의 AI 비서 창에서 누른 「해결 시도하기」
  const ask = n.route && typeof n.route === 'object' ? (n.route as { error_help?: unknown }).error_help : null
  if (isErrorHelpAsk(ask)) return void openErrorHelp(ask)
  const to = fromTarget(n.route)
  if (to) go(to)
}
