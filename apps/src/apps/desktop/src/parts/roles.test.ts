// @vitest-environment jsdom
import { beforeEach, describe, expect, it } from 'vitest'
import type { RoleSetting } from '../api-types'
import { setLang, t } from '../i18n'
import { BUILTIN_ROLES, firstRole, roleAbout, roleLabel, roleOptions, skillKey } from './roles'

const role = (name: string, o: Partial<RoleSetting> = {}): RoleSetting => ({ name, title: '', builtin: true, enabled: true, changed: false, model: '', effort: '', skill: '', skills: [], ...o })

describe('역할 이름', () => {
  beforeEach(() => setLang('ko'))
  it('앱에 든 역할과 스킬에는 모두 문구가 있다', () => {
    const folders = Object.keys(import.meta.glob('../../../../../skills/{roles,role-skills}/*/SKILL.md')).map((p) => p.split('/').at(-2)!)
    const roles = folders.filter((f) => f.startsWith('role-')).map((f) => f.slice(5))
    expect(roles.sort()).toEqual([...BUILTIN_ROLES].sort())
    for (const r of roles) expect(roleAbout(r)).not.toBe('')
    const skills = folders.filter((f) => !f.startsWith('role-'))
    expect(skills.length).toBeGreaterThan(20)
    for (const s of skills) expect(t(skillKey(s)), s).not.toContain('roles.skill_')
  })
  it('지난 Run 의 역할은 그때 이름으로 보이고, 내 역할은 설정의 이름이 먼저다', () => {
    expect([roleLabel('design'), roleLabel('pm'), roleLabel('designer')]).toEqual(['디자인', 'PM', '디자인'])
    const mine = [role('pm', { title: '우리 PM', builtin: false }), role('reviewer', { title: '리뷰어', builtin: false })]
    expect([roleLabel('pm', mine), roleLabel('reviewer', mine), roleLabel('gone', mine)]).toEqual(['우리 PM', '리뷰어', 'gone'])
  })
  it('끈 역할은 고르는 목록에서 빠지고, 이미 고른 것은 남는다', () => {
    const roles = [role('developer', { enabled: false }), role('planner'), role('sales', { enabled: false })]
    const names = (keep?: string) => roleOptions(roles, keep).map((o) => o.value)
    expect(names()).toEqual(['planner'])
    expect(names('sales')).toEqual(['planner', 'sales'])
    expect(names('gone')).toEqual(['planner', 'gone'])
    expect(firstRole(roles)).toBe('planner')
    expect(firstRole([role('planner'), role('developer')])).toBe('developer')
    expect(firstRole([])).toBeUndefined()
  })
})
