import { describe, expect, it } from 'vitest'
import type { Message, Meta } from '../../api-types'
import { stepOf, traceView } from './steps'

const tool = (text: string | null, meta: Meta): Message => ({ session_id: 'S', seq: 3, role: 'tool', text, meta, at: '2026-12-15T00:00:00Z' })

describe('서버가 저장한 도구 단계', () => {
  it('이름 · 요약 · 상태를 meta.tool 에서 읽는다', () => {
    expect(stepOf(tool('mcp__tting-task-manager__run_plan: 01M9', { tool: { id: 'toolu_1', name: 'mcp__tting-task-manager__run_plan', parent: null, input: { run: '01M9' }, done: true, isError: false } }))).toEqual({
      id: 'toolu_1',
      name: 'run_plan',
      summary: '01M9',
      parent: null,
      done: true,
      error: false,
      background: null,
    })
    const run = stepOf(tool('Bash: cargo test', { tool: { id: 't2', name: 'Bash', parent: 't1', input: null } }))
    expect(run).toMatchObject({ name: 'Bash', summary: 'cargo test', parent: 't1', done: false })
    expect(stepOf(tool('Agent: look', { tool: { id: 't3', name: 'Agent', done: true, isError: true, background: true } }))).toMatchObject({ error: true, background: true })
  })
  it('meta 가 비어도 글 한 줄로 이름을 보인다', () => {
    expect(stepOf(tool('Read: /a.rs', {}))).toMatchObject({ id: null, name: 'Read', summary: '/a.rs' })
  })
  it('펼친 내용의 줄 목록을 글로 잇는다', () => {
    expect(traceView({ kind: 'command', tool: 'Bash', command: 'pwd', description: null, output: ['/a', '/b'], truncated: false, is_error: false })).toEqual({ kind: 'output', command: 'pwd', output: '/a\n/b' })
    expect(traceView({ kind: 'changes', tool: 'Edit', file: '/a.rs', diff: ['-a', '+b'], truncated: false, secret_masked: false, is_error: false })).toEqual({ kind: 'diff', file: '/a.rs', diff: '-a\n+b' })
    expect(traceView({ kind: 'mcp', server: 'tting-task-manager', tool: 'run_plan', input: { run: 'R' }, result: ['ok'], truncated: false, is_error: false })).toEqual({ kind: 'output', command: 'tting-task-manager · run_plan {"run":"R"}', output: 'ok' })
  })
})
