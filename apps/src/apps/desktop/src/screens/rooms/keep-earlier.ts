// 열어 둔 대화가 이미 받은 앞줄을 지킨다 (화면 없이 시험한다)
import type { Message } from '../../api-types'
import { stepOf } from './steps'

/** 서버가 따로 말하지 않으면 주는 줄 수 · 한 번에 줄 수 있는 가장 많은 줄 수 (`chat.messages`) */
const PAGE = 200
const MOST = 1000

/**
 * 서버는 최근 줄만 준다. 긴 대화에 새 줄이 올 때마다 맨 앞줄이 빠지면 읽던 글이 위로 밀리므로, 빠진 앞줄을 이어 둔다.
 * 다른 대화이거나 그 사이에 못 받은 줄이 있으면 새로 받은 것만 쓴다.
 */
export function keepEarlier(had: readonly Message[], got: Message[]): Message[] {
  const first = got[0]
  const last = had.at(-1)
  if (!first || !last || last.session_id !== first.session_id || last.seq < first.seq - 1) return got
  const earlier = had.filter((m) => m.seq < first.seq)
  return earlier.length ? [...earlier, ...got].slice(-MOST) : got
}

/** 다음에 달라고 할 줄 수 (비우면 서버가 정한 만큼). 앞에 아직 끝나지 않은 단계가 있으면 거기까지 다시 받아야 끝난 것을 안다 */
export function linesToAsk(had: readonly Message[]): number | undefined {
  const i = had.findIndex((m) => {
    if (m.role !== 'tool') return false
    const step = stepOf(m)
    return !step.done || step.background === true
  })
  // 백 줄 단위로 넉넉히: 줄이 늘 때마다 값이 바뀌면 그때마다 두 번 부른다
  const lines = i < 0 ? 0 : Math.ceil((had.length - i) / 100 + 1) * 100
  return lines > PAGE ? Math.min(MOST, lines) : undefined
}
