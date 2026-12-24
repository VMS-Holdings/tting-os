import { describe, expect, it } from 'vitest'
import type { ContextParts } from '../../api-types'
import { contextPercent, hasTokens, messageRows, partRows, share, spentTotal, tokenAmount, toolName } from './token-usage'

const PARTS: ContextParts = {
  used: [
    { id: 'system_prompt', name: 'System prompt', tokens: 5_700 },
    { id: 'mcp_tools', name: 'MCP tools', tokens: 31_300 },
    { id: 'messages', name: 'Messages', tokens: 212_400 },
    { id: 'skills', name: 'Skills', tokens: 9_900 },
  ],
  buffer: 33_000,
  free: 707_700,
  messages: { user: 1_200, assistant: 18_600, tool_calls: 9_800, tool_results: 176_300 },
  tools: [{ name: 'Read', tokens: 98_200 }],
}

describe('세션의 토큰', () => {
  it('토큰 수는 0 · 47 · 0.2K · 285.9K · 1M · 25.5M 으로 적는다', () => {
    expect([0, 47, 50, 200, 1_900, 9_323, 33_000, 119_000, 285_900, 681_100].map(tokenAmount)).toEqual(['0', '47', '0.1K', '0.2K', '1.9K', '9.3K', '33K', '119K', '285.9K', '681.1K'])
    expect([999_949, 999_960, 1_000_000, 1_048_576, 1_215_100, 25_472_200, 24_800_000, 1_500_000_000].map(tokenAmount)).toEqual(['999.9K', '1M', '1M', '1M', '1.2M', '25.5M', '24.8M', '1.5B'])
    expect(tokenAmount(-3)).toBe('0')
  })

  it('문맥이 찬 정도는 한도를 알 때만 있다', () => {
    expect(Math.round(contextPercent({ tokens: 285_900, max: 1_000_000 })!)).toBe(29)
    expect(Math.round(contextPercent({ tokens: 9_323, max: 1_048_576 })!)).toBe(1)
    expect(contextPercent({ tokens: 63_400, max: null })).toBeNull()
    expect(contextPercent(null)).toBeNull()
    expect(share(212_400, 1_000_000)).toBe('21.2%')
    expect(share(9_900, 1_000_000)).toBe('1.0%')
  })

  it('쓴 양은 넷의 합이고, 문맥도 쓴 양도 없으면 보일 것이 없다', () => {
    const tokens = { input: 200, output: 102_000, cache_write: 570_000, cache_read: 24_800_000 }
    expect(tokenAmount(spentTotal(tokens))).toBe('25.5M')
    const none = { input: 0, output: 0, cache_write: 0, cache_read: 0 }
    expect(hasTokens({ tokens: none, context: null })).toBe(false)
    expect(hasTokens({ tokens, context: null })).toBe(true)
    expect(hasTokens({ tokens: none, context: { tokens: 0, max: 1_048_576, parts: null } })).toBe(true)
  })

  it('항목은 대화가 먼저, 나머지는 많이 쓴 것부터다', () => {
    expect(partRows(PARTS).map((p) => p.id)).toEqual(['messages', 'mcp_tools', 'skills', 'system_prompt'])
  })

  it('대화 아래의 줄은 합이 대화와 같다: 첨부는 나머지다', () => {
    const rows = messageRows(PARTS)
    expect(rows.map((r) => r.id)).toEqual(['user', 'assistant', 'tool_calls', 'tool_results', 'attachments'])
    expect(rows.at(-1)!.tokens).toBe(6_500)
    expect(rows.reduce((n, r) => n + r.tokens, 0)).toBe(212_400)
    const small = { ...PARTS, used: [{ id: 'messages', name: 'Messages', tokens: 100 }] }
    expect(messageRows(small).find((r) => r.id === 'attachments')).toBeUndefined()
  })

  it('MCP 도구는 서버 이름을 뗀다', () => {
    expect(['Read', 'mcp__tting-task-manager__get_item', 'mcp__probe__lookup_row'].map(toolName)).toEqual(['Read', 'get_item', 'lookup_row'])
  })
})
