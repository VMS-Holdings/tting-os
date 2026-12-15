// 떠 있는 새 할 일 입력의 규칙: 제목 짓기와 첫 메시지를 보낼 수 있는지.
import type { Provider } from '../api-types'

const TITLE_MAX = 120

/** 제목은 첫 줄이다 */
export const titleOf = (text: string): string => (text.split('\n').find((l) => l.trim()) ?? '').trim().slice(0, TITLE_MAX)

const engineOf = (model: string) => (model.startsWith('agy:') ? 'agy' : 'claude')

/** 그 모델의 CLI 가 설치돼 있고 로그인했다. agy 는 계정 사본이 없으면 로그인했는지 알 수 없어 설치만 본다 */
export function modelReady(providers: Provider[] | undefined, model: string | null): boolean {
  const id = model ? engineOf(model) : null
  const p = providers?.find((x) => x.id === id)
  return !!p && p.installed !== false && (id === 'agy' || !!p.primary)
}
