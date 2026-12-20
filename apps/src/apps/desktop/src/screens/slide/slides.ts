// 슬라이드 앱의 순수 계산: 마크다운을 `---` 줄에서 장으로 나누고 다시 잇는다. 나눴다 이으면 글이 그대로다.
const BREAK = /\n?\r?\n-{3,}[ \t]*\r?\n\n?/
const SEP = '\n\n---\n\n'

export const splitSlides = (text: string): string[] => text.replace(/\r?\n$/, '').split(BREAK)

export const joinSlides = (slides: string[]): string => slides.join(SEP) + '\n'

/** 장의 이름: 첫 줄에서 제목 기호를 뗀 글 */
export const slideTitle = (slide: string): string => (slide.split('\n').find((l) => l.trim()) ?? '').replace(/^#+\s*/, '').trim()
