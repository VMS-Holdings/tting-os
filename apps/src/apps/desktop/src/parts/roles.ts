// Run 역할: 기본 셋(developer · design · pm)은 i18n 이름, 내 역할은 설정의 보이는 이름
import type { RoleSetting } from '../api-types'
import { t } from '../i18n'
import { useLatest } from '../shell/data'

export const BUILTIN_ROLES = ['developer', 'design', 'pm'] as const
type Builtin = (typeof BUILTIN_ROLES)[number]

const isBuiltin = (name: string): name is Builtin => (BUILTIN_ROLES as readonly string[]).includes(name)

export function roleLabel(name: string, roles?: RoleSetting[]): string {
  if (isBuiltin(name)) return t(`chat.role_${name}`)
  return roles?.find((r) => r.name === name)?.title || name
}

/** 설정의 역할 목록 (불러오기 전에는 기본 셋) */
export function useRoles(active: boolean): RoleSetting[] {
  const q = useLatest('agents.work', {}, { active, scopes: ['settings', 'agents', 'skills'] })
  return (
    q.data?.roles ??
    BUILTIN_ROLES.map((name) => ({ name, title: '', builtin: true, model: '', effort: '' as const, skill: `roles/role-${name}` }))
  )
}

export const roleOptions = (roles: RoleSetting[]) => roles.map((r) => ({ value: r.name, label: roleLabel(r.name, roles) }))
