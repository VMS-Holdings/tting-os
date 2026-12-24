// 세션의 토큰 · 문맥 씨앗 (화면 시안의 숫자)
import type { ContextParts, Session } from '../api-types'

type Seed = Pick<Session, 'tokens' | 'context' | 'cost_usd'>

const CLAUDE_MAX = 1_000_000
const BUFFER = 33_000

/** Claude 세션의 구성: 대화의 양과 많이 쓴 도구만 다르고, 나머지 항목은 같은 설정에서 온다 */
function parts(messages: ContextParts['messages'] & { attachments: number }, tools: [string, number][], fixed: [string, string, number][] = FIXED): ContextParts {
  const { attachments, ...by } = messages
  const whole = by.user + by.assistant + by.tool_calls + by.tool_results + attachments
  const used = [{ id: 'messages', name: 'Messages', tokens: whole }, ...fixed.map(([id, name, tokens]) => ({ id, name, tokens }))]
  const sum = used.reduce((n, p) => n + p.tokens, 0)
  return { used, buffer: BUFFER, free: CLAUDE_MAX - BUFFER - sum, messages: by, tools: tools.map(([name, tokens]) => ({ name, tokens })) }
}

const FIXED: [string, string, number][] = [
  ['system_prompt', 'System prompt', 5_700],
  ['system_tools', 'System tools', 15_100],
  ['mcp_tools', 'MCP tools', 31_300],
  ['mcp_instructions', 'MCP server instructions', 6_200],
  ['custom_agents', 'Custom agents', 1_900],
  ['memory_files', 'Memory files', 3_400],
  ['skills', 'Skills', 9_900],
]
const SMALL: [string, string, number][] = [
  ['system_prompt', 'System prompt', 3_600],
  ['system_tools', 'System tools', 11_400],
  ['mcp_tools', 'MCP tools', 12_400],
  ['mcp_instructions', 'MCP server instructions', 2_100],
  ['custom_agents', 'Custom agents', 1_900],
  ['memory_files', 'Memory files', 600],
  ['skills', 'Skills', 5_200],
]

const claude = (p: ContextParts): Session['context'] => ({ tokens: p.used.reduce((n, x) => n + x.tokens, 0), max: CLAUDE_MAX, parts: p })

export const NO_TOKENS: Pick<Session, 'tokens' | 'context'> = { tokens: { input: 0, output: 0, cache_write: 0, cache_read: 0 }, context: null }

export const TOKEN_SEEDS: Record<string, Seed> = {
  // 할 일 대화
  S3001: {
    tokens: { input: 100, output: 13_000, cache_write: 102_000, cache_read: 1_100_000 },
    context: claude(parts({ user: 900, assistant: 6_400, tool_calls: 2_100, tool_results: 31_800, attachments: 4_300 }, [['mcp__tting-task-manager__get_item', 14_200], ['mcp__tting-task-manager__list_runs', 9_100], ['Agent', 8_500]])),
    cost_usd: 1.28,
  },
  // Antigravity 는 문맥의 크기와 한도만 알려 준다
  S3003: { tokens: { input: 22_600, output: 1_900, cache_write: 0, cache_read: 27_900 }, context: { tokens: 9_323, max: 1_048_576, parts: null }, cost_usd: 0.27 },
  // 터미널에서 돈 세션은 기록 파일에서 센다: 한도와 구성이 없다
  S3005: { tokens: { input: 300, output: 8_200, cache_write: 64_000, cache_read: 412_000 }, context: { tokens: 63_400, max: null, parts: null }, cost_usd: 0.41 },
  // Run A
  S3101: {
    tokens: { input: 200, output: 102_000, cache_write: 570_000, cache_read: 24_800_000 },
    context: claude(parts({ user: 1_200, assistant: 18_600, tool_calls: 9_800, tool_results: 176_300, attachments: 6_500 }, [['Read', 98_200], ['Bash', 41_000], ['Grep', 21_600], ['Agent', 15_500]])),
    cost_usd: 3.79,
  },
  // Run B
  S3102: {
    tokens: { input: 100, output: 6_100, cache_write: 41_000, cache_read: 318_000 },
    context: claude(parts({ user: 400, assistant: 1_900, tool_calls: 300, tool_results: 900, attachments: 500 }, [['Read', 1_200]], SMALL)),
    cost_usd: 0.68,
  },
}
