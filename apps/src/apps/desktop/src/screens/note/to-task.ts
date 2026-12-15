// 노트 글에서 할 일로 만들 줄을 뽑는다.

const CHECK = /^\s*(?:[-*+]|\d+[.)])\s+\[([ xX])\]\s+/
const MARKER = /^\s*(?:#{1,6}\s+|>\s*|(?:[-*+]|\d+[.)])\s+)/

/** 줄 머리의 목록 · 체크 · 번호 · 인용 · 제목 표시와 굵게 · 기울임 표시를 뗀 글 */
export function plainLine(line: string): string {
  return line
    .replace(CHECK, '')
    .replace(MARKER, '')
    .replace(/(\*\*|__|\*|_|`)(.+?)\1/g, '$2')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .trim()
}

/** 고른 글이 있으면 그 줄들(이미 체크한 줄은 뺀다), 없으면 본문에서 아직 체크하지 않은 체크 목록 줄 */
export function taskLines(body: string, selection: string | null): string[] {
  const picked = selection?.trim() || null
  const lines = (picked ?? body).split('\n')
  const keep = picked ? (l: string) => CHECK.exec(l)?.[1] !== 'x' && CHECK.exec(l)?.[1] !== 'X' : (l: string) => CHECK.exec(l)?.[1] === ' '
  return lines.filter(keep).map(plainLine).filter(Boolean)
}

/** 줄들을 할 일 하나의 본문으로 */
export const asBody = (lines: string[]): string => lines.map((l) => `- ${l}`).join('\n')
