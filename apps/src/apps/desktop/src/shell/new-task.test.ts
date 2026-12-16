import { describe, expect, it } from 'vitest'
import type { Provider } from '../api-types'
import { modelReady, titleOf } from './new-task'

const provider = (id: string, over: Partial<Provider> = {}): Provider => ({ id, accounts: [], primary: null, usage: null, installed: true, switchable: true, ...over })

describe('떠 있는 새 할 일 입력', () => {
  it('제목은 첫 줄이다 (빈 줄은 건너뛴다)', () => {
    expect(titleOf('정산 보고서 초안\n지난달 숫자부터')).toBe('정산 보고서 초안')
    expect(titleOf('\n\n  둘째 줄이 첫 글  \n셋째')).toBe('둘째 줄이 첫 글')
    expect(titleOf('   ')).toBe('')
    expect(titleOf('가'.repeat(300))).toHaveLength(120)
  })
  it('모델의 CLI 가 설치돼 있고 로그인한 주 계정이 있어야 첫 메시지를 보낸다', () => {
    const list = [provider('claude', { primary: 'work' }), provider('agy', { installed: false, primary: 'x' })]
    expect(modelReady(list, 'claude-opus-5-5')).toBe(true)
    expect(modelReady(list, 'agy:gemini-4')).toBe(false)
    expect(modelReady([provider('claude')], 'claude-opus-5-5')).toBe(false)
    expect(modelReady([provider('claude', { installed: false, primary: 'work' })], 'claude-opus-5-5')).toBe(false)
    expect(modelReady([provider('agy')], 'agy:gemini-4')).toBe(true)
    expect(modelReady(undefined, 'claude-opus-5-5')).toBe(false)
    expect(modelReady(list, null)).toBe(false)
  })
})
