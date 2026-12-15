// 떠 있는 새 할 일 입력의 규칙: 제목 짓기와 첫 메시지를 보낼 수 있는지.
import type { Provider } from '../api-types'

const TITLE_MAX = 120

/** 제목은 첫 줄이다 */
export const titleOf = (text: string): string => (text.split('\n').find((l) => l.trim()) ?? '').trim().slice(0, TITLE_MAX)

const engineOf = (model: string) => (model.startsWith('agy:') ? 'agy' : 'claude')

/** 그 모델의 CLI 가 설치돼 있고 로그인한 주 계정이 있다 (「시작하기」의 모델 확인과 같은 기준) */
export function modelReady(providers: Provider[] | undefined, model: string | null): boolean {
  const p = model ? providers?.find((x) => x.id === engineOf(model)) : undefined
  return !!p && p.installed !== false && !!p.primary
}
