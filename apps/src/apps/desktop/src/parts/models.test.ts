import { expect, it, vi } from 'vitest'
import type { Effort } from '../api-types'
import { fromFields, joinModel, modelChoices, modelLabel, modelOptions, splitModel, switchModel, toFields } from './models'

vi.mock('../i18n', () => ({ t: (k: string) => k }))

it('모델 id 를 읽기 쉬운 이름으로 바꾼다', () => {
  for (const [id, label] of [
    ['claude-opus-5-5', 'Claude Opus 5.5'],
    ['claude-opus-5', 'Claude Opus 5'],
    ['claude-opus-5-5-max', 'Claude Opus 5.5 (work.effort_max)'],
    ['claude-haiku-4-5-20251001', 'Claude Haiku 4.5'],
    ['agy:gemini-4-neon-high', 'Gemini 4 Neon (work.effort_high)'],
    ['agy:gemini-4-flash', 'Gemini 4 Flash'],
    ['agy:claude-sonnet-5-5-low', 'Claude Sonnet 5.5 · Antigravity (work.effort_low)'],
    ['agy:gemini-pro-orchestrator', 'Gemini Pro Orchestrator'],
    ['opus', 'opus'],
    ['us.anthropic/x', 'us.anthropic/x'],
    ['', ''],
  ])
    expect(modelLabel(id), id).toBe(label)
})

const catalog = (chat_models: string[], model_efforts: Record<string, Effort[]> = {}) => ({ chat_models, model_efforts })

it('같은 계열에 더 새 것이 있는 Claude 모델만 이전 버전이다', () => {
  const ids = ['claude-opus-5-5', 'claude-fable-5-2', 'claude-haiku-5-5', 'claude-fable-5-1', 'claude-haiku-4-5-20251001', 'claude-opus-5', 'claude-opus-4-8', 'agy:gemini-4-neon-high', 'agy:gemini-3-neon-high', 'opus']
  expect(modelOptions(modelChoices(catalog(ids))).filter((m) => m.older).map((m) => m.id)).toEqual(['claude-fable-5-1', 'claude-haiku-4-5-20251001', 'claude-opus-5', 'claude-opus-4-8'])
  expect(modelOptions(modelChoices(catalog(['claude-opus-5']))).some((m) => m.older)).toBe(false)
})

it('모델 값은 모델과 노력으로 갈라지고 다시 합쳐진다', () => {
  for (const [id, model, effort] of [
    ['claude-opus-5-5-high', 'claude-opus-5-5', 'high'],
    ['claude-opus-5-5', 'claude-opus-5-5', ''],
    ['agy:gemini-4-neon-xhigh', 'agy:gemini-4-neon', 'xhigh'],
    ['agy:gemini-pro-orchestrator', 'agy:gemini-pro-orchestrator', ''],
  ] as const) {
    expect(splitModel(id)).toEqual({ model, effort })
    expect(joinModel({ model, effort })).toBe(id)
  }
  expect(joinModel({ model: '', effort: 'high' })).toBe('')
})

it('노력을 따로 적는 설정에서도 Antigravity 의 노력은 모델 id 에 남는다', () => {
  expect(toFields({ model: 'claude-opus-5-5', effort: 'low' })).toEqual({ model: 'claude-opus-5-5', effort: 'low' })
  expect(toFields({ model: 'agy:gemini-4-neon', effort: 'low' })).toEqual({ model: 'agy:gemini-4-neon-low', effort: '' })
  expect(fromFields('agy:gemini-4-neon-low', 'max')).toEqual({ model: 'agy:gemini-4-neon', effort: 'low' })
  expect(fromFields('', 'max')).toEqual({ model: '', effort: 'max' })
})

it('노력마다 하나씩 온 모델은 한 줄로 모으고, 그 모델이 받는 노력만 고른다', () => {
  const all = catalog(['claude-opus-5-5', 'claude-opus-4-6', 'claude-haiku-4-5', 'agy:gemini-4-carbon-medium', 'agy:gemini-4-carbon-high', 'agy:gemini-4-carbon-low', 'agy:gemini-pro-orchestrator'], {
    'claude-opus-4-6': ['low', 'medium', 'high', 'max'],
    'claude-haiku-4-5': [],
  })
  const choices = modelChoices(all)
  expect(choices.map((c) => [c.model, c.efforts])).toEqual([
    ['claude-opus-5-5', ['', 'low', 'medium', 'high', 'xhigh', 'max']],
    ['claude-opus-4-6', ['', 'low', 'medium', 'high', 'max']],
    ['claude-haiku-4-5', ['']],
    ['agy:gemini-4-carbon', ['low', 'medium', 'high']],
    ['agy:gemini-pro-orchestrator', ['']],
  ])
  // 쓰던 노력이 있으면 그대로, 없으면 Claude 는 기본, Antigravity 는 CLI 가 맨 앞에 둔 것
  expect(switchModel(choices, 'agy:gemini-4-carbon', 'high').effort).toBe('high')
  expect(switchModel(choices, 'agy:gemini-4-carbon', 'max').effort).toBe('medium')
  expect(switchModel(choices, 'claude-opus-4-6', 'xhigh').effort).toBe('')
  expect(switchModel(choices, 'claude-opus-5-5', 'high', ['claude-opus-5-5-high', 'claude-opus-5-5']).effort).toBe('low')
  // 목록에서 사라진 현재 값은 맨 앞에
  expect(modelChoices(all, { model: 'agy:gemini-3-neon', effort: 'high' })[0]).toMatchObject({ model: 'agy:gemini-3-neon', efforts: ['high'] })
})
