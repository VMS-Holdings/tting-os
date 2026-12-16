import { expect, it, vi } from 'vitest'
import { modelLabel, modelOptions } from './models'

vi.mock('../i18n', () => ({ t: (k: string) => k }))

it('모델 id 를 읽기 쉬운 이름으로 바꾼다', () => {
  for (const [id, label] of [
    ['claude-opus-5-5', 'Claude Opus 5.5'],
    ['claude-opus-5', 'Claude Opus 5'],
    ['claude-haiku-4-5-20251001', 'Claude Haiku 4.5'],
    ['agy:gemini-4-neon-high', 'Gemini 4 Neon (High)'],
    ['agy:gemini-4-flash', 'Gemini 4 Flash'],
    ['agy:claude-sonnet-5-5-low', 'Claude Sonnet 5.5 (Low)'],
    ['agy:gemini-pro-orchestrator', 'Gemini Pro Orchestrator'],
    ['opus', 'opus'],
    ['us.anthropic/x', 'us.anthropic/x'],
    ['', ''],
  ])
    expect(modelLabel(id), id).toBe(label)
})

it('같은 계열에 더 새 것이 있는 Claude 모델만 이전 버전이다', () => {
  const ids = ['claude-opus-5-5', 'claude-fable-5-2', 'claude-haiku-5-5', 'claude-fable-5-1', 'claude-haiku-4-5-20251001', 'claude-opus-5', 'claude-opus-4-8', 'agy:gemini-4-neon-high', 'agy:gemini-3-neon-high', 'opus']
  expect(modelOptions(ids).filter((m) => m.older).map((m) => m.id)).toEqual(['claude-fable-5-1', 'claude-haiku-4-5-20251001', 'claude-opus-5', 'claude-opus-4-8'])
  expect(modelOptions(['claude-opus-5']).some((m) => m.older)).toBe(false)
})
