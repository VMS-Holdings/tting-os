// 「지켜보기 추가」 창의 주소 칸: 고른 할 일의 원문 주소로 채운다

/** 지켜볼 수 있는 주소인가 (`watch.add` 가 받는 http(s) 링크) */
export const isHttpUrl = (s: string | null | undefined): s is string => !!s && /^https?:\/\//.test(s.trim())

/**
 * 할 일을 고른 뒤의 주소 칸. `filled` 는 앞서 자동으로 채워 둔 값(없으면 '').
 * 사람이 직접 적은 주소는 그대로 둔다. 칸이 비었거나 자동으로 채운 그대로면 고른 할 일의 원문 주소로 바꾸고, 원문 주소가 없는 할 일이면 비운다.
 */
export function urlAfterPick(typed: string, filled: string, source: string | null | undefined): { url: string; filled: string } {
  if (typed.trim() && typed !== filled) return { url: typed, filled }
  const next = isHttpUrl(source) ? source.trim() : ''
  return { url: next, filled: next }
}
