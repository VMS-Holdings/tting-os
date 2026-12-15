import { describe, expect, it } from 'vitest'
import { dueChoices, isOverdue, localToday } from './due'

const on = (day: string) => dueChoices(new Date(`${day}T10:00:00`)).map((c) => `${c.id}:${c.date}`)

describe('기한이 지났는지', () => {
  const task = (due: string | null, status: 'todo' | 'done' | 'canceled' = 'todo') => ({ due, status })
  it('어제까지만 지난 것이다. 오늘이 기한이면 아직이다', () => {
    expect(isOverdue(task('2026-12-15'), '2026-12-16')).toBe(true)
    expect(isOverdue(task('2026-12-16'), '2026-12-16')).toBe(false)
    expect(isOverdue(task('2026-12-17'), '2026-12-16')).toBe(false)
    expect(isOverdue(task(null), '2026-12-16')).toBe(false)
    expect(isOverdue(task(localToday()))).toBe(false)
  })
  it('끝났거나 취소한 할 일은 지나지 않는다', () => {
    expect(isOverdue(task('2026-12-01', 'done'), '2026-12-16')).toBe(false)
    expect(isOverdue(task('2026-12-01', 'canceled'), '2026-12-16')).toBe(false)
  })
})

describe('기한 빨리 고르기', () => {
  it('화요일: 오늘 · 내일 · 이번 주 금요일 · 다음 주 월요일', () => {
    expect(on('2026-12-15')).toEqual(['today:2026-12-15', 'tomorrow:2026-12-16', 'friday:2026-12-18', 'monday:2026-12-21'])
  })
  it('목요일 · 금요일에는 금요일이 내일 · 오늘과 겹쳐 빠진다', () => {
    expect(on('2026-12-17')).toEqual(['today:2026-12-17', 'tomorrow:2026-12-18', 'monday:2026-12-21'])
    expect(on('2026-12-18')).toEqual(['today:2026-12-18', 'tomorrow:2026-12-19', 'monday:2026-12-21'])
  })
  it('일요일에는 월요일이 내일과 겹쳐 빠지고, 월요일에는 다음 주 월요일이다', () => {
    expect(on('2026-12-20')).toEqual(['today:2026-12-20', 'tomorrow:2026-12-21', 'friday:2026-12-25'])
    expect(on('2026-12-21')).toEqual(['today:2026-12-21', 'tomorrow:2026-12-22', 'friday:2026-12-25', 'monday:2026-12-28'])
  })
  it('달이 넘어가도 날짜가 맞다', () => {
    expect(on('2026-12-30')).toEqual(['today:2026-12-30', 'tomorrow:2026-12-31', 'friday:2027-01-01', 'monday:2027-01-04'])
  })
})
