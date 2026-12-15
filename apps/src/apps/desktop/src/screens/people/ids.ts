// People 사람 상세의 계정 id 칸: 칸 이름 · 입력 안내 · 저장 값 (화면 없이 시험한다).
import type { PersonIdField } from '../../api-types'
import type { MsgKey } from '../../i18n'

export const ID_LABELS: Record<PersonIdField, MsgKey> = {
  email: 'people.id_email',
  github: 'server.provider.github',
  linear: 'server.provider.linear',
  slack: 'server.provider.slack',
  atlassian: 'server.provider.atlassian',
  notion: 'server.provider.notion',
}

export const ID_HINTS: Record<PersonIdField, MsgKey> = {
  email: 'people.id_hint_email',
  github: 'people.id_hint_github',
  linear: 'people.id_hint_linear',
  slack: 'people.id_hint_slack',
  atlassian: 'people.id_hint_atlassian',
  notion: 'people.id_hint_notion',
}

/** 입력 → 저장 값. 앞뒤 빈칸만 빼고, 비면 칸을 지운다(null) */
export function idValue(draft: string): string | null {
  return draft.trim() || null
}

export function idChanged(current: string | null | undefined, draft: string): boolean {
  return idValue(draft) !== (current ?? null)
}
