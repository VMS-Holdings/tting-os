import { describe, expect, it } from 'vitest'
import { toLocal, toUtc } from './time'

describe('반복 실행 시각 변환', () => {
  it('서울 월 08:40 → UTC 일 23:40, 되돌리면 그대로', () => {
    const u = toUtc([1], 8 * 60 + 40, 540)
    expect(u).toEqual({ weekdays: [0], at_minute: 23 * 60 + 40 })
    expect(toLocal(u.weekdays, u.at_minute, 540)).toEqual({ weekdays: [1], minute: 8 * 60 + 40 })
  })
  it('토요일이 넘어가면 일요일(0)로 돈다', () => {
    expect(toUtc([0], 30, -300).weekdays).toEqual([0])
    expect(toLocal([6], 23 * 60, 120).weekdays).toEqual([0])
  })
})
