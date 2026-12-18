// @vitest-environment jsdom
import { describe, expect, it } from 'vitest'
import { findQuote } from '../src/lib/highlight'

const root = (html: string) => {
  const d = document.createElement('div')
  d.innerHTML = html
  return d
}

describe('findQuote', () => {
  it('한 글자 마디 안의 인용', () => {
    const r = findQuote(root('<p>Show the change in percentage points.</p>'), 'percentage points')
    expect(r?.toString()).toBe('percentage points')
  })

  it('굵은 글 · 글자 층처럼 여러 마디에 걸친 인용', () => {
    const r = findQuote(root('<p><strong>A. Big</strong> number — 3.42%</p>'), 'Big number')
    expect(r?.toString()).toBe('Big number')
  })

  it('공백 · 줄바꿈은 하나로 본다', () => {
    const r = findQuote(root('<span>vs.</span>\n   <span>last week</span>'), 'vs. last week')
    expect(r?.toString().replace(/\s+/g, ' ')).toBe('vs. last week')
  })

  it('없으면 null', () => {
    expect(findQuote(root('<p>WoW</p>'), 'vs. last week')).toBeNull()
  })
})
