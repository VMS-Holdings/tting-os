import { describe, expect, it } from 'vitest'
import type { KnowledgeWork } from '../../api-types'
import { changeDetail, metaRows, otherNeighbors, roleTag, statementCount, workRef, workTitle, workTone } from './detail'

const run: KnowledgeWork = { kind: 'run', task: '#T1001', run: 'R4001', letter: 'A', title: 'Write the query', state: 'working', pr: null }
const task: KnowledgeWork = { kind: 'task', task: '#T1001', run: null, letter: null, title: 'Automate ad billing report', state: 'in_review', pr: null }
const label = (w: KnowledgeWork) => (w.kind === 'run' ? `Run ${w.letter}` : w.task!)

describe('지식 한 건', () => {
  it('바뀐 것의 아랫줄은 왜 · 만든 작업 · 근거 순이고 없는 것은 뺀다', () => {
    const c = { at: '2026-12-22T01:00:00Z', what: 'x', why: null, source: 'PR #231', work: 0 }
    expect(changeDetail(c, [run, task], label)).toBe('Run A · PR #231')
    expect(changeDetail({ ...c, why: 'Corrections pile up on D+1', work: null, source: 'Slack #ads-dev' }, [run], label)).toBe('Corrections pile up on D+1 · Slack #ads-dev')
    expect(changeDetail({ ...c, source: null, work: 5 }, [run], label)).toBe('')
  })
  it('만든 작업의 점은 Run 과 할 일의 상태 색을 따른다', () => {
    expect([workTone(run), workTone(task), workTone({ ...task, state: 'todo' }), workTone({ ...run, state: null })]).toEqual(['warn', 'ok', 'idle', 'idle'])
  })
  it('할 일 번호는 사람이 읽는 것만 보이고, 이름표가 없으면 제목부터 보인다', () => {
    expect([workRef('#T1001'), workRef('#01MACQ7Z3K9X2B4D6F8H0JKMNP'), workRef('01MACQ7Z3K9X2B4D6F8H0JKMNP'), workRef(null)]).toEqual(['#T1001', null, null, null])
    expect(workTitle(run, 'Run A')).toBe('Run A · Write the query')
    expect(workTitle(task, '#T1001')).toBe('#T1001 Automate ad billing report')
    expect(workTitle(task, '')).toBe('Automate ad billing report')
  })
  it('엔티티의 지식 수는 종류별 묶음을 모두 더하고, 꼬리표는 적용 범위 · 사람의 몫에만 붙는다', () => {
    const item = { key: 'k', title: 't', text: null, role: 'about' as const, at: null }
    expect(statementCount({ statements: [{ kind: 'policy', items: [item] }, { kind: 'fact', items: [item, item] }] })).toBe(3)
    expect(statementCount({})).toBe(0)
    expect([roleTag('about'), roleTag('applies_to'), roleTag('decided_by'), roleTag('requested_by')]).toEqual([null, 'applies_to', 'decided', 'requested'])
  })
  it('엔티티의 이웃은 위에서 보인 지식 · 속한 곳 · 포함하는 것을 뺀 나머지다', () => {
    const nb = (key: string, rel: string) => ({ key, title: key, type: 'fact', rel })
    const item = { key: 'rule-a', title: 't', text: null, role: 'about' as const, at: null }
    const d = { neighbors: [nb('rule-a', 'about'), nb('queue', 'part_of'), nb('project', 'part_of'), nb('fact-b', 'mentions')], statements: [{ kind: 'rule', items: [item] }], parts: [{ key: 'queue', title: 'q', type: 'system' }], part_of: [{ key: 'project', title: 'p', type: 'project' }] }
    expect(otherNeighbors(d).map((n) => n.key)).toEqual(['fact-b'])
    expect(otherNeighbors({ neighbors: d.neighbors })).toHaveLength(4)
  })
  it('메타는 위에서 보인 키와 빈 값을 빼고 묶음 값은 한 줄로 편다', () => {
    const rows = metaRows({ type: 'fact', change: { what: 'x' }, sources: [], relations: [], aliases: ['a'], community: 'c', time: { result_at: '2026-12-22T10:00:00+09:00' }, value: null })
    expect(rows).toEqual([
      ['type', 'fact'],
      ['time', '{"result_at":"2026-12-22T10:00:00+09:00"}'],
    ])
  })
})
