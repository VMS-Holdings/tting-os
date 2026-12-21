import { describe, expect, it } from 'vitest'
import { approvalView, toolName } from './approval'

describe('승인 카드에 적을 글', () => {
  it('내부 접두사를 뗀다', () => {
    expect(toolName('mcp__tting-task-manager__run_request')).toBe('run_request')
    expect(toolName('Bash')).toBe('Bash')
  })

  it('Run 시작: 무엇을 · 역할 · 모델', () => {
    const v = approvalView({ tool: 'mcp__tting-task-manager__run_request', input: { task: '#T1001', role: 'developer', note: 'Add weekly billing rollup view' } })
    expect(v.title).toBe('chat.approval_run')
    expect(v.rows.map((r) => [r.label, r.value])).toEqual([
      ['chat.approval_what', 'Add weekly billing rollup view'],
      ['chat.role', 'developer'],
    ])
  })

  it('명령 실행 · 파일 고치기는 명령과 경로를 코드로 보인다', () => {
    const bash = approvalView({ tool: 'Bash', input: { command: 'pnpm test', description: 'Run the tests' } })
    expect(bash.title).toBe('chat.approval_command')
    expect(bash.rows).toEqual([
      { label: 'chat.approval_cmd', name: 'command', value: 'pnpm test', code: true },
      { label: 'chat.approval_why', name: 'description', value: 'Run the tests' },
    ])
    expect(approvalView({ tool: 'Edit', input: { file_path: '/a/b.ts', old_string: 'x', new_string: 'y' } }).rows).toEqual([{ label: 'chat.approval_file', name: 'file_path', value: '/a/b.ts', code: true }])
  })

  it('모르는 도구는 글로 된 칸을 넷까지, 긴 글은 줄여서', () => {
    const v = approvalView({ tool: 'mcp__notion__create_page', input: { title: 'Plan', parent: 'p1', body: 'x'.repeat(400), n: 3, nested: { a: 1 }, extra: 'e', more: 'm' } })
    expect(v.title).toBe('chat.approval_tool')
    expect(v.tool).toBe('create_page')
    expect(v.rows.map((r) => r.name)).toEqual(['title', 'parent', 'body', 'n'])
    expect(v.rows[2]!.value.length).toBe(241)
    expect(approvalView({ tool: 'x', input: null }).rows).toEqual([])
  })
})
