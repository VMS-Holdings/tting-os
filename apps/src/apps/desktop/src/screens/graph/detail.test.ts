import { describe, expect, it } from 'vitest'
import type { KnowledgeWork } from '../../api-types'
import { changeDetail, metaRows, workTone } from './detail'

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
  it('메타는 위에서 보인 키와 빈 값을 빼고 묶음 값은 한 줄로 편다', () => {
    const rows = metaRows({ type: 'fact', changes: [{ what: 'x' }], sources: [], relations: [], community: 'c', time: { result_at: '2026-12-22T10:00:00+09:00' }, value: null })
    expect(rows).toEqual([
      ['type', 'fact'],
      ['time', '{"result_at":"2026-12-22T10:00:00+09:00"}'],
    ])
  })
})
