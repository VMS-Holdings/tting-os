// 승인 카드에 적을 글: 도구 이름과 JSON 입력을 「무엇을 하려는지」로 바꾼다. 모르는 도구는 입력의 글 칸을 넷까지 그대로 보인다.
import type { Approval } from '../../api-types'
import type { MsgKey } from '../../i18n'

export interface ApprovalRow {
  /** 아는 칸의 이름. 모르는 도구는 입력의 키(`name`)를 그대로 쓴다 */
  label: MsgKey | null
  name: string
  value: string
  code?: boolean
}

export interface ApprovalView {
  title: MsgKey
  /** 내부 접두사(`mcp__<서버>__`)를 뗀 도구 이름 */
  tool: string
  rows: ApprovalRow[]
}

const CLIP = 240
const MAX_ROWS = 4

export const toolName = (tool: string): string => tool.split('__').pop() || tool

function text(v: unknown): string | null {
  const s = typeof v === 'string' ? v.trim() : typeof v === 'number' || typeof v === 'boolean' ? String(v) : ''
  if (!s) return null
  return s.length > CLIP ? `${s.slice(0, CLIP)}…` : s
}

type Spec = { title: MsgKey; rows: [MsgKey, string, boolean?][] }

const KNOWN: Record<string, Spec> = {
  run_request: { title: 'chat.approval_run', rows: [['chat.approval_what', 'note'], ['chat.role', 'role'], ['common.model', 'model']] },
  Bash: { title: 'chat.approval_command', rows: [['chat.approval_cmd', 'command', true], ['chat.approval_why', 'description']] },
  Write: { title: 'chat.approval_edit', rows: [['chat.approval_file', 'file_path', true]] },
  Edit: { title: 'chat.approval_edit', rows: [['chat.approval_file', 'file_path', true]] },
  MultiEdit: { title: 'chat.approval_edit', rows: [['chat.approval_file', 'file_path', true]] },
  NotebookEdit: { title: 'chat.approval_edit', rows: [['chat.approval_file', 'notebook_path', true]] },
  Read: { title: 'chat.approval_read', rows: [['chat.approval_file', 'file_path', true]] },
  WebFetch: { title: 'chat.approval_fetch', rows: [['chat.approval_url', 'url', true], ['chat.approval_why', 'prompt']] },
  WebSearch: { title: 'chat.approval_search', rows: [['chat.approval_query', 'query']] },
}

export function approvalView(a: Pick<Approval, 'tool' | 'input'>): ApprovalView {
  const tool = toolName(a.tool)
  const input = (a.input && typeof a.input === 'object' && !Array.isArray(a.input) ? a.input : {}) as Record<string, unknown>
  const spec = KNOWN[tool]
  if (spec) {
    const rows = spec.rows.flatMap(([label, name, code]): ApprovalRow[] => {
      const value = text(input[name])
      return value ? [{ label, name, value, ...(code ? { code } : {}) }] : []
    })
    return { title: spec.title, tool, rows }
  }
  const rows = Object.entries(input)
    .flatMap(([name, v]): ApprovalRow[] => {
      const value = text(v)
      return value ? [{ label: null, name, value }] : []
    })
    .slice(0, MAX_ROWS)
  return { title: 'chat.approval_tool', tool, rows }
}

/** 한 줄로: 무엇을 묻는지 (오늘 화면의 「내 차례」) */
export const approvalTitle = (tool: string, t: (key: MsgKey, vars?: Record<string, string>) => string): string => t(approvalView({ tool, input: null }).title, { tool: toolName(tool) })
