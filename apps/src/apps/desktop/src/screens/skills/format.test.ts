import { describe, expect, it } from 'vitest'
import { approxTokens, dayLabel, dayParts, formatBytes, formatCount, formatTokens, splitCode } from './format'

describe('스킬 화면의 숫자 · 날짜 표기', () => {
  it('토큰 수는 812 · 1.2k · 340k · 1.2M 으로 적는다', () => {
    expect([0, 812, 999, 1000, 1234, 2000, 9940, 9960, 12_345, 340_000, 999_400].map(formatTokens)).toEqual(['0', '812', '999', '1k', '1.2k', '2k', '9.9k', '10k', '12k', '340k', '999k'])
    expect([999_600, 1_200_000, 9_960_000, 48_300_000, 1_500_000_000].map(formatTokens)).toEqual(['1M', '1.2M', '10M', '48M', '1.5B'])
  })
  it('음수 · 소수는 0 이상의 정수로 본다', () => {
    expect(formatTokens(-5)).toBe('0')
    expect(formatTokens(811.6)).toBe('812')
  })
  it('어림한 토큰은 ~ 를 붙인다', () => {
    expect(approxTokens(1234)).toBe('~1.2k')
  })
  it('호출 수는 그 언어의 자릿수 구분으로 적는다', () => {
    expect(formatCount(12345, 'en')).toBe('12,345')
    expect(formatCount(12345, 'fr')).toMatch(/^12\s345$/)
  })
  it('파일 크기', () => {
    expect([0, 812, 1024, 1536, 20_480, 3_400_000].map(formatBytes)).toEqual(['0 B', '812 B', '1 KB', '1.5 KB', '20 KB', '3.2 MB'])
  })
  it('날짜는 올해면 월 · 일, 다른 해면 연도까지 적는다', () => {
    const now = new Date('2026-12-16T09:00:00')
    expect(dayLabel('2026-12-14', 'en', now)).toBe('12/14')
    expect(dayLabel('2026-12-14T08:30:00', 'ko', now)).toBe('12. 14.')
    expect(dayLabel('2025-03-02', 'en', now)).toBe('3/2/2025')
    expect(dayLabel('not a date', 'en', now)).toBe('')
  })
  it('표와 제목의 날짜 조각: 두 자리 월 · 일과 그 언어의 요일, 다른 해면 연도까지', () => {
    const now = new Date('2026-12-17T09:00:00')
    expect(dayParts('2026-12-07', 'ko', now)).toEqual({ month: '12', day: '07', weekday: '월', date: '12월 7일' })
    expect(dayParts('2026-12-17', 'en', now)).toEqual({ month: '12', day: '17', weekday: 'Thu', date: 'December 17' })
    expect(dayParts('2025-12-30', 'ko', now).date).toBe('2025년 12월 30일')
  })
  it('백틱으로 싼 말만 코드로 가른다', () => {
    expect(splitCode('Rename `name` to match `old-helper`.')).toEqual(['Rename ', 'name', ' to match ', 'old-helper', '.'])
    expect(splitCode('a lone ` stays')).toEqual(['a lone ` stays'])
    expect(splitCode('plain')).toEqual(['plain'])
  })
})
