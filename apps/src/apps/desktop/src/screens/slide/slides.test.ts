import { describe, expect, it } from 'vitest'
import { joinSlides, slideTitle, splitSlides } from './slides'

describe('slides', () => {
  it('--- 줄에서 장을 나누고, 다시 이으면 같은 장들이다', () => {
    const slides = splitSlides('# One\n\nhello\n\n---\n\n## Two\n- a\n-----\nThree\n')
    expect(slides).toEqual(['# One\n\nhello', '## Two\n- a', 'Three'])
    expect(splitSlides(joinSlides(slides))).toEqual(slides)
    // 쓰는 중의 끝 줄바꿈도 왕복에서 남는다
    expect(splitSlides(joinSlides(['a\n', 'b\n\n']))).toEqual(['a\n', 'b\n\n'])
  })

  it('글 안의 --- 는 줄 전체일 때만 나눈다', () => {
    expect(splitSlides('a --- b')).toEqual(['a --- b'])
  })

  it('장 이름은 첫 줄의 글이다', () => {
    expect(slideTitle('\n## Results\nmore')).toBe('Results')
    expect(slideTitle('')).toBe('')
  })
})
