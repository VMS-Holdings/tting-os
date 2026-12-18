// 떠 있는 새 할 일 입력의 규칙: 제목 짓기와 첫 메시지를 보낼 수 있는지.
import type { Provider } from '../api-types'

const TITLE_MAX = 120

const FENCE_OR_RULE = /^(?:```|~~~).*$|^(?:-{3,}|\*{3,}|_{3,})$/
const LINE_MARK = /^(?:#{1,6}\s+|>\s*|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)/
const INLINE_MARK = /\*\*|__|~~|`/g

const plainLine = (line: string) => line.trim().replace(FENCE_OR_RULE, '').replace(LINE_MARK, '').replace(INLINE_MARK, '').trim()

/** 제목은 첫 줄이다 */
export const titleOf = (text: string): string => (text.split('\n').map(plainLine).find(Boolean) ?? '').slice(0, TITLE_MAX)

/** 할 일 본문. 제목 한 줄뿐이면 없다 */
export function bodyOf(text: string): string | undefined {
  const body = text.trim()
  const lines = body.split('\n').filter((l) => l.trim())
  if (!lines.length || (lines.length === 1 && plainLine(lines[0]!) === titleOf(body))) return undefined
  return body
}

const engineOf = (model: string) => (model.startsWith('agy:') ? 'agy' : 'claude')

/** 그 모델의 CLI 가 설치돼 있고 로그인했다. agy 는 계정 사본이 없으면 로그인했는지 알 수 없어 설치만 본다 */
export function modelReady(providers: Provider[] | undefined, model: string | null): boolean {
  const id = model ? engineOf(model) : null
  const p = providers?.find((x) => x.id === id)
  return !!p && p.installed !== false && (id === 'agy' || !!p.primary)
}
