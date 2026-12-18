// 대화 기록을 그릴 단위(말 · 도구 단계 묶음)와 결과물 카드 자리 (화면 없이 시험한다)
import type { Message, Preview } from '../../api-types'
import { stepOf } from './steps'

export type Block = { kind: 'msg'; m: Message } | { kind: 'steps'; items: Message[] }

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

/** 결과물 카드 자리: 그 파일을 쓴 단계 뒤 첫 답 아래, 답이 없으면 그 단계 묶음 아래, 순번을 모르면 맨 끝 */
export function cardSlots(blocks: Block[], outputs: readonly Preview[]): Map<number, Preview[]> {
  const out = new Map<number, Preview[]>()
  const put = (i: number, p: Preview) => out.set(i, [...(out.get(i) ?? []), p])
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
