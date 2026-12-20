// 서버가 저장한 도구 단계(`meta.tool`, b01 §chat_messages)와 펼친 내용(`chat.trace`)을 화면 모양으로 읽는다.
import type { Message, TraceResult } from '../../api-types'

export interface Step {
  id: string | null
  name: string
  summary: string
  parent: string | null
  done: boolean
  error: boolean
  /** 뒤에서 돌린 Agent: true 도는 중 · false 끝남 · null 아님 */
  background: boolean | null
}

const text = (v: unknown) => (typeof v === 'string' && v ? v : null)

/** `mcp__tting-task-manager__run_plan` → `run_plan` */
const shortName = (n: string) => /^mcp__.+?__(.+)$/.exec(n)?.[1] ?? n

export function stepOf(m: Message): Step {
  const tool = (m.meta.tool ?? {}) as Record<string, unknown>
  const line = m.text ?? ''
  const name = text(tool.name) ?? /^([\w.-]+): /.exec(line)?.[1] ?? 'tool'
  return {
    id: text(tool.id),
    name: shortName(name),
    summary: line.startsWith(`${name}: `) ? line.slice(name.length + 2) : line,
    parent: text(tool.parent),
    done: tool.done === true,
    error: tool.isError === true,
    background: typeof tool.background === 'boolean' ? tool.background : null,
  }
}

export type TraceView = { kind: 'diff'; file: string; diff: string } | { kind: 'output'; command: string; output: string }

export function traceView(r: TraceResult): TraceView {
  if (r.kind === 'changes') return { kind: 'diff', file: r.file ?? '', diff: r.diff.join('\n') }
  if (r.kind === 'command') return { kind: 'output', command: r.command, output: r.output.join('\n') }
  return { kind: 'output', command: `${r.server} · ${r.tool} ${JSON.stringify(r.input ?? {})}`, output: r.result.join('\n') }
}
