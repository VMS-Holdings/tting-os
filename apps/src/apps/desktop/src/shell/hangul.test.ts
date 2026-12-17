import { describe, expect, it } from 'vitest'
import { hangulComposer } from './hangul'

type Step = [inputType: string, data: string | null] | number | string

/** 입력기가 낸 순서대로 넣는다. 숫자는 keydown 의 keyCode, 글자는 변경 키. 셸에 간 것과 xterm 에 넘긴 것을 한 줄로 적는다 */
function play(steps: Step[]) {
  const out: string[] = []
  let shown = ''
  const c = hangulComposer(
    (s) => out.push(s),
    (s) => (shown = s),
  )
  for (const s of steps) {
    if (Array.isArray(s)) {
      if (!c.input({ inputType: s[0], data: s[1], isComposing: false })) out.push(`xterm:${s[1]}`)
    } else if (!c.keydown(typeof s === 'number' ? { keyCode: s, key: '' } : { keyCode: 0, key: s }) && typeof s === 'number') out.push(`key:${s}`)
  }
  return { out, shown: () => shown, c }
}
const put = (s: string): Step => ['insertText', s]
const fix = (s: string): Step => ['insertReplacementText', s]

describe('한글 조합 (WebKit, macOS 두벌식)', () => {
  it('음절이 끝날 때마다 완성된 글자를 한 번씩 보낸다', () => {
    // Safari 26.2 에서 「안녕하세요」와 Enter (xterm.js #6284 의 기록)
    const { out, shown } = play([
      put('ㅇ'), 229, fix('아'), 229, fix('안'), 229, fix('안'),
      put('ㄴ'), 229, fix('녀'), 229, fix('녕'), 229, fix('녕'),
      put('ㅎ'), 229, fix('하'), 229, fix('핫'), 229, fix('하'),
      put('세'), 229, fix('셍'), 229, fix('세'),
      put('요'), 229, fix('요'), 13,
    ])
    expect(out).toEqual(['안', '녕', '하', '세', '요', 'key:13'])
    expect(shown()).toBe('')
  })

  it('조합 중인 음절을 보여 주고, 변경 키로는 끊지 않는다', () => {
    const { out, shown } = play([put('ㅎ'), 229, fix('하'), 229, 'Shift', fix('했'), 229])
    expect(out).toEqual([])
    expect(shown()).toBe('했')
  })

  it('지운 음절은 보내지 않는다', () => {
    const { out } = play([put('ㅇ'), 229, ['deleteContentBackward', null], 229, 13])
    expect(out).toEqual(['key:13'])
  })

  it('뒤에 온 문장 부호와 빈칸은 음절 다음에 보낸다', () => {
    expect(play([put('아'), 229, put('.'), 229]).out).toEqual(['아', '.'])
    expect(play([put('아'), 229, put(' '), 229]).out).toEqual(['아', ' '])
    expect(play([put('아'), 229, 32]).out).toEqual(['아', 'key:32'])
  })

  it('포커스를 잃으면 들고 있던 음절을 보낸다', () => {
    const { out, c } = play([put('세'), 229])
    c.flush()
    c.flush()
    expect(out).toEqual(['세'])
  })

  it('한글이 아니거나 조합 이벤트가 있는 입력은 xterm 에 맡긴다', () => {
    expect(play([65, put('🙂'), fix('é'), 229]).out).toEqual(['key:65', 'xterm:🙂', 'xterm:é', 'key:229'])
    const { c } = play([])
    expect(c.input({ inputType: 'insertCompositionText', data: '한', isComposing: true })).toBe(false)
  })
})
