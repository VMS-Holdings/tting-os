// 대화 기록을 그릴 단위(말 · 도구 단계 묶음)와 결과물 카드 자리 (화면 없이 시험한다)
import type { Message } from '../../api-types'
import { stepOf } from './steps'

export type Block = { kind: 'msg'; m: Message } | { kind: 'steps'; items: Message[] }

/** 내가 적지 않은 말: 끊긴 답 이어 가기(`resume`) · 맡긴 요청(`delegate`) · 맡긴 일의 답(`delegated`) */
export function autoOf(m: Message): 'resume' | 'delegate' | 'delegated' | null {
  const a = m.role === 'user' ? m.meta.auto : null
  return a === 'resume' || a === 'delegate' || a === 'delegated' ? a : null
}

/** 부모 Agent 가 대화 안에 있는 단계는 메인 흐름에서 빼고 그 아래에 그린다 */
export function blocksOf(lines: Message[]): Block[] {
  const ids = new Set(lines.filter((m) => m.role === 'tool').map((m) => stepOf(m).id))
  const out: Block[] = []
  for (const m of lines) {
    if (m.role === 'tool') {
      const p = stepOf(m).parent
      if (p && ids.has(p)) continue
      const last = out[out.length - 1]
      if (last?.kind === 'steps') last.items.push(m)
      else out.push({ kind: 'steps', items: [m] })
    } else out.push({ kind: 'msg', m })
  }
  return out
}

/** 기록에 카드로 붙는 파일: 할 일의 결과물 · 일반 대화가 만든 파일 */
export interface Made {
  id: string
  seq: number | null
}

/** 결과물 카드 자리: 그 파일을 쓴 단계 뒤 첫 답 아래, 답이 없으면 그 단계 묶음 아래, 순번을 모르면 맨 끝 */
export function cardSlots<T extends Made>(blocks: Block[], outputs: readonly T[]): Map<number, T[]> {
  const out = new Map<number, T[]>()
  const put = (i: number, p: T) => out.set(i, [...(out.get(i) ?? []), p])
  for (const p of outputs) {
    const seq = p.seq
    let at = blocks.length - 1
    if (seq !== null) {
      const answer = blocks.findIndex((b) => b.kind === 'msg' && b.m.role === 'assistant' && b.m.seq > seq)
      const step = blocks.findIndex((b) => b.kind === 'steps' && b.items.some((m) => m.seq === seq))
      at = answer >= 0 ? answer : step >= 0 ? step : at
    }
    if (at >= 0) put(at, p)
  }
  return out
}
