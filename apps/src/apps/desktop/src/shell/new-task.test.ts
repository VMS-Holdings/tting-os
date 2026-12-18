import { describe, expect, it } from 'vitest'
import type { Provider } from '../api-types'
import { bodyOf, modelReady, titleOf } from './new-task'

const provider = (id: string, over: Partial<Provider> = {}): Provider => ({ id, accounts: [], primary: null, usage: null, installed: true, switchable: true, ...over })

describe('떠 있는 새 할 일 입력', () => {
  it('제목은 첫 줄이다 (빈 줄은 건너뛴다)', () => {
    expect(titleOf('정산 보고서 초안\n지난달 숫자부터')).toBe('정산 보고서 초안')
    expect(titleOf('\n\n  둘째 줄이 첫 글  \n셋째')).toBe('둘째 줄이 첫 글')
    expect(titleOf('   ')).toBe('')
    expect(titleOf('가'.repeat(300))).toHaveLength(120)
  })
  it('제목에서 마크다운 표시를 뺀다', () => {
    expect(titleOf('# 정산 보고서\n\n지난달 숫자부터')).toBe('정산 보고서')
    expect(titleOf('## **급함** `v2` 배포')).toBe('급함 v2 배포')
    expect(titleOf('- [ ] 견적 받기\n- 계약')).toBe('견적 받기')
    expect(titleOf('1. 첫째\n2. 둘째')).toBe('첫째')
    expect(titleOf('> 인용한 말')).toBe('인용한 말')
    expect(titleOf('```ts\nconst a = 1\n```')).toBe('const a = 1')
    expect(titleOf('---\nsnake_case 이름 a*b')).toBe('snake_case 이름 a*b')
  })
  it('본문은 제목 한 줄 말고 더 있을 때만', () => {
    expect(bodyOf('# 정산 보고서')).toBeUndefined()
    expect(bodyOf('정산 보고서  ')).toBeUndefined()
    expect(bodyOf('   ')).toBeUndefined()
    expect(bodyOf('# 정산 보고서\n\n지난달 숫자부터')).toBe('# 정산 보고서\n\n지난달 숫자부터')
    expect(bodyOf('가'.repeat(300))).toHaveLength(300)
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
