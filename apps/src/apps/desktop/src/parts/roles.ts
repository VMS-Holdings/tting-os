// Run 역할과 역할 스킬의 보이는 이름 · 설명: 앱에 든 것은 i18n 문구, 내 것은 적은 글 그대로
import type { RoleSetting, RoleSkill } from '../api-types'
import { type MsgKey, t } from '../i18n'
import { useLatest } from '../shell/data'

export const BUILTIN_ROLES = ['developer', 'designer', 'planner', 'manager', 'ai', 'marketing', 'sales', 'hr', 'learning', 'legal', 'life'] as const
type Builtin = (typeof BUILTIN_ROLES)[number]
/** 지난 Run 의 기록에만 남은 이름 */
const PAST_ROLES = ['design', 'pm'] as const

const oneOf = <T extends string>(list: readonly T[], name: string): name is T => list.some((x) => x === name)
export const isBuiltinRole = (name: string): name is Builtin => oneOf(BUILTIN_ROLES, name)

export function roleLabel(name: string, roles?: RoleSetting[]): string {
  if (isBuiltinRole(name)) return t(`roles.name_${name}`)
  const title = roles?.find((r) => r.name === name)?.title
  if (title) return title
  return oneOf(PAST_ROLES, name) ? t(`roles.name_${name}`) : name
}

export const roleAbout = (name: string): string => (isBuiltinRole(name) ? t(`roles.desc_${name}`) : '')

export const skillKey = (name: string) => `roles.skill_${name.replaceAll('-', '_')}` as MsgKey

/** 스킬의 설명을 고쳤거나 내가 만든 스킬이면 그 글을 보인다 */
export const skillAbout = (s: Pick<RoleSkill, 'name' | 'description' | 'own_description'>): string => (s.own_description ? s.description : t(skillKey(s.name)))

const unread = (name: Builtin): RoleSetting => ({ name, title: '', builtin: true, enabled: true, changed: false, model: '', effort: '', skill: `roles/role-${name}`, skills: [] })

/** 설정의 역할 목록 (불러오기 전에는 앱에 든 역할) */
export function useRoles(active: boolean): RoleSetting[] {
  const q = useLatest('agents.work', {}, { active, scopes: ['settings', 'agents', 'skills'] })
  return q.data?.roles ?? BUILTIN_ROLES.map(unread)
}

/** 고를 수 있는 역할: 켜 둔 것. `keep` 은 꺼졌거나 지워졌어도 목록에 남길, 이미 고른 이름 */
export function roleOptions(roles: RoleSetting[], keep?: string) {
  const names = roles.filter((r) => r.enabled || r.name === keep).map((r) => r.name)
  if (keep && !names.includes(keep)) names.push(keep)
  return names.map((name) => ({ value: name, label: roleLabel(name, roles) }))
}

/** 새 Run 에 처음 골라 둘 역할 */
export const firstRole = (roles: RoleSetting[]): string | undefined => {
  const on = roles.filter((r) => r.enabled)
  return (on.find((r) => r.name === 'developer') ?? on[0])?.name
}
