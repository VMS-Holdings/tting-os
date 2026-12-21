// 할 일 칸(위)과 할 일 대화(아래) 사이 경계의 자리 (px)
export const HEAD_MIN = 112
/** 글에 맞춰 스스로 커지는 데까지. 그다음은 칸 안에서 스크롤한다 */
export const HEAD_MAX = 360
export const CHAT_MIN = 200

/** 할 일 칸의 높이: 끌어서 정한 값, 없으면 글의 높이만큼 (최대 `HEAD_MAX`, 방의 절반) */
export function headHeight({ content, room, chosen }: { content: number; room: number; chosen: number | null }): number {
  const most = chosen === null ? Math.min(HEAD_MAX, room / 2) : room - CHAT_MIN
  return Math.round(Math.max(HEAD_MIN, Math.min(chosen ?? content, most)))
}
