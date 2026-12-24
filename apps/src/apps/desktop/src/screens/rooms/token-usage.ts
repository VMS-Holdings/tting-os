// 세션의 토큰 표시에 쓰는 계산: 수 표기 · 문맥이 찬 정도 · 패널의 줄
import type { ContextParts, Session, SessionTokens } from '../../api-types'

/** 이보다 작으면 `0K` 로 보이므로 수 그대로 적는다 */
const PLAIN_UNDER = 50
const one = (x: number): string => String(Number(x.toFixed(1)))

/** 토큰 수: `0` · `47` · `0.2K` · `285.9K` · `1M` · `25.5M` */
export function tokenAmount(n: number): string {
  const v = Math.max(0, Math.round(n))
  if (v < PLAIN_UNDER) return String(v)
  const k = v / 1e3
  if (k < 999.95) return `${one(k)}K`
  return k < 999_950 ? `${one(k / 1e3)}M` : `${one(k / 1e6)}B`
}

export const spentTotal = (t: SessionTokens): number => t.input + t.output + t.cache_write + t.cache_read

export const hasTokens = (s: Pick<Session, 'tokens' | 'context'>): boolean => !!s.context || spentTotal(s.tokens) > 0

export const contextPercent = (c: { tokens: number; max: number | null } | null | undefined): number | null => (c?.max ? (c.tokens / c.max) * 100 : null)

export const share = (tokens: number, max: number): string => `${((tokens / max) * 100).toFixed(1)}%`

const MESSAGES = 'messages'

/** 패널의 항목 줄: 대화가 맨 앞, 나머지는 많이 쓴 것부터 */
export function partRows(parts: ContextParts): ContextParts['used'] {
  const rest = parts.used.filter((p) => p.id !== MESSAGES).sort((a, b) => b.tokens - a.tokens)
  return [...parts.used.filter((p) => p.id === MESSAGES), ...rest]
}

export type MessageRow = 'user' | 'assistant' | 'tool_calls' | 'tool_results' | 'attachments'

/** 대화 아래의 줄. CLI 가 주는 첨부 수치에는 다른 항목(스킬 목록 · 시스템 프롬프트)에 든 것까지 있어, 첨부는 대화에서 나머지 넷을 뺀 값으로 적는다 */
export function messageRows(parts: ContextParts): { id: MessageRow; tokens: number }[] {
  const m = parts.messages
  const whole = parts.used.find((p) => p.id === MESSAGES)?.tokens ?? 0
  const attachments = Math.max(0, whole - m.user - m.assistant - m.tool_calls - m.tool_results)
  const rows: { id: MessageRow; tokens: number }[] = [
    { id: 'user', tokens: m.user },
    { id: 'assistant', tokens: m.assistant },
    { id: 'tool_calls', tokens: m.tool_calls },
    { id: 'tool_results', tokens: m.tool_results },
    { id: 'attachments', tokens: attachments },
  ]
  return rows.filter((r) => r.tokens > 0)
}

/** 도구 이름. MCP 도구는 서버 이름을 뗀다 (`mcp__tting-task-manager__get_item` → `get_item`) */
export const toolName = (name: string): string => name.replace(/^mcp__.+?__/, '')
