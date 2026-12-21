import { describe, expect, it } from 'vitest'
import { answerText, nextBlank } from './answers'

const BLANK = '(not answered)'

describe('Run 에 보내는 답', () => {
  // pairwise: 질문 수 × 적은 정도 × 글 모양
  it.each([
    [[''], ''],
    [['  top 5 '], 'Q1: top 5'],
    [['one\ntwo'], 'Q1: one two'],
    [[' ', ''], ''],
    [['', 'b'], `Q1: ${BLANK}\nQ2: b`],
    [['a', 'b'], 'Q1: a\nQ2: b'],
    [['', '\n', ' '], ''],
    [['a', '', 'c'], `Q1: a\nQ2: ${BLANK}\nQ3: c`],
    [[' a', 'b ', ' c '], 'Q1: a\nQ2: b\nQ3: c'],
    [['x\n\n y', ''], `Q1: x y\nQ2: ${BLANK}`],
  ])('%j', (answers, want) => {
    expect(answerText(answers, BLANK)).toBe(want)
  })

  it('다음 빈칸은 뒤에서 먼저 찾고 없으면 앞으로 돌아간다', () => {
    expect(nextBlank(['a', '', ''], 0)).toBe(1)
    expect(nextBlank(['', 'b', 'c'], 2)).toBe(0)
    expect(nextBlank(['a', ' ', 'c'], 1)).toBe(1)
    expect(nextBlank(['a', 'b'], 0)).toBeNull()
  })
})

/** 돌릴 때마다 같은 무작위 */
function dice(seed: number) {
  let s = seed
  return (n: number) => ((s = (s * 1103515245 + 12345) % 2147483648), Math.floor((s / 2147483648) * n))
}

describe('답의 속성', () => {
  const WORDS = ['', ' ', 'yes', 'Q2: no', 'a: b', '한글 답', ' 두\n줄 ', '#ads']
  const cases = Array.from({ length: 300 }, (_, i) => {
    const d = dice(i + 1)
    return Array.from({ length: 1 + d(6) }, () => WORDS[d(WORDS.length)]!)
  })
  const tidy = (s: string) => s.trim().replace(/\s*\n\s*/g, ' ')
  const read = (text: string) => text.split('\n').map((l) => l.replace(/^Q\d+: /, '')).map((x) => (x === BLANK ? '' : x))

  it('왕복: 질문마다 한 줄이고 되읽으면 적은 답이 나온다', () => {
    for (const a of cases) {
      const text = answerText(a, BLANK)
      if (a.every((x) => !x.trim())) expect(text).toBe('')
      else expect(read(text)).toEqual(a.map(tidy))
    }
  })
  it('멱등: 되읽은 답을 다시 보내도 같다', () => {
    for (const a of cases) {
      const text = answerText(a, BLANK)
      if (text) expect(answerText(read(text), BLANK)).toBe(text)
    }
  })
  it('불변식: 빈칸이 있을 때만 다음 칸이 있고, 그 칸은 비어 있다', () => {
    for (const a of cases)
      for (let i = 0; i < a.length; i++) {
        const n = nextBlank(a, i)
        expect(n === null).toBe(a.every((x) => !!x.trim()))
        if (n !== null) expect(a[n]!.trim()).toBe('')
      }
  })
})
