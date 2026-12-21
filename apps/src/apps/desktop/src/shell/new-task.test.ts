import { describe, expect, it } from 'vitest'
import { bodyOf, titleOf } from './new-task'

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
})
