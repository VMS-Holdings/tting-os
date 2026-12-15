import { describe, expect, it } from 'vitest'
import { asBody, plainLine, taskLines } from './to-task'

describe('노트에서 할 일로 만들 줄', () => {
  it('줄 머리 표시와 강조 표시를 뗀다', () => {
    expect(plainLine('- [ ] **Send** the quote')).toBe('Send the quote')
    expect(plainLine('  2. Ship `billing` retries')).toBe('Ship billing retries')
    expect(plainLine('> see [the plan](./q1/page.md)')).toBe('see the plan')
    expect(plainLine('## Goals')).toBe('Goals')
    expect(plainLine('   ')).toBe('')
  })

  it('고른 글이 없으면 아직 체크하지 않은 체크 목록 줄만', () => {
    const body = '**To do**\n\n- [ ] Send the quote\n- [x] Book the room\n* [ ] Draft the checklist\n- plain bullet\n'
    expect(taskLines(body, null)).toEqual(['Send the quote', 'Draft the checklist'])
    expect(taskLines('no checklist here', null)).toEqual([])
    expect(taskLines(body, '   ')).toEqual(['Send the quote', 'Draft the checklist'])
  })

  it('고른 글은 빈 줄과 이미 체크한 줄을 빼고 줄마다', () => {
    expect(taskLines('whatever', '- Annual plan\n\n- [x] done already\n1. Team seats from 3\n')).toEqual(['Annual plan', 'Team seats from 3'])
    expect(taskLines('whatever', 'one sentence')).toEqual(['one sentence'])
  })

  it('하나로 묶을 때의 본문', () => {
    expect(asBody(['a', 'b'])).toBe('- a\n- b')
  })
})
