import { describe, expect, it } from 'vitest'
import { isHttpUrl, urlAfterPick } from './watch-url'

const LINEAR = 'https://linear.app/acme/issue/ADS-412'
const GITHUB = 'https://github.com/acme/web/pull/1882'

describe('지켜보기 추가: 할 일을 고르면 주소 칸이 채워진다', () => {
  it('빈 칸이면 고른 할 일의 원문 주소로 채운다', () => {
    expect(urlAfterPick('', '', LINEAR)).toEqual({ url: LINEAR, filled: LINEAR })
    expect(urlAfterPick('  ', '', ` ${LINEAR} `)).toEqual({ url: LINEAR, filled: LINEAR })
  })
  it('자동으로 채운 그대로면 다른 할 일을 골랐을 때 그 할 일의 주소로 바꾼다', () => {
    expect(urlAfterPick(LINEAR, LINEAR, GITHUB)).toEqual({ url: GITHUB, filled: GITHUB })
  })
  it('원문 주소가 없는 할 일로 바꾸면 앞서 채운 주소를 비운다', () => {
    expect(urlAfterPick(LINEAR, LINEAR, null)).toEqual({ url: '', filled: '' })
    expect(urlAfterPick('', '', undefined)).toEqual({ url: '', filled: '' })
  })
  it('사람이 직접 적은 주소는 덮어쓰지 않는다', () => {
    const own = 'https://example.com/thread/7'
    expect(urlAfterPick(own, '', LINEAR)).toEqual({ url: own, filled: '' })
    // 자동으로 채운 뒤 고쳐 적은 것도 직접 적은 것이다
    expect(urlAfterPick(`${LINEAR}#comment-3`, LINEAR, GITHUB)).toEqual({ url: `${LINEAR}#comment-3`, filled: LINEAR })
  })
  it('http(s) 가 아닌 원문 주소는 채우지 않는다 (지켜볼 수 없다)', () => {
    expect(urlAfterPick('', '', 'slack://channel?team=T1&id=C1')).toEqual({ url: '', filled: '' })
    expect(isHttpUrl('http://intra.acme.test/wiki')).toBe(true)
    expect(isHttpUrl('mailto:alex@acme.test')).toBe(false)
    expect(isHttpUrl(null)).toBe(false)
  })
})
