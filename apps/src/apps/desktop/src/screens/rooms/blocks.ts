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

/** 받아 온 기록보다 앞. 말의 순번은 1 부터다 */
export const FRONT = 0

/** 마크다운 글의 첫 줄을 한 줄 제목으로 */
export const firstLine = (md: string): string =>
  (md.split('\n').find((l) => l.trim()) ?? '')
    .replace(/^\s*(?:#{1,6}|>|[-*+]|\d+[.)])\s+/, '')
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\*\*|__|`/g, '')
    .trim()

const REPORTS = ['run_draft', 'run_pr', 'run_done', 'run_ask']
const isReport = (m: Message) => m.role === 'tool' && REPORTS.includes(stepOf(m).name)
const askedAfter = (lines: readonly Message[], seq: number) => lines.some((m) => m.role === 'user' && m.seq > seq)

/** Run 이 마지막으로 낸 결과 */
export interface Report {
  seq: number
  at: string
  /** 이 차례에 초안을 냈다. 서버는 옛 초안을 지우지 않아서 초안이 지금 것인지는 이것으로 안다 */
  draft: boolean
  /** 그 뒤에 새로 시킨 말이 있다: 지난 결과다 */
  past: boolean
}

export function lastReport(lines: readonly Message[]): Report | null {
  const reports = lines.filter((x) => isReport(x) && !stepOf(x).error)
  const m = reports.at(-1)
  if (!m) return null
  const asked = lines.findLast((x) => x.role === 'user' && x.seq < m.seq)?.seq ?? 0
  return {
    seq: m.seq,
    at: m.at,
    draft: reports.some((x) => x.seq > asked && stepOf(x).name === 'run_draft'),
    past: askedAfter(lines, m.seq),
  }
}

/** 결과가 나온 자리와, 그 뒤에 새로 시켰는지. 결과를 남기고도 실패로 적힌 보고가 있어 그것도 자리로 본다.
 *  받아 온 기록에 보고가 없으면 맨 앞이고, 앞줄이 잘린 기록이면 그 앞에서 나온 지난 결과다 */
export function resultPlace(lines: readonly Message[]): { seq: number; past: boolean } {
  const seq = (lastReport(lines) ?? lines.findLast(isReport))?.seq
  return seq === undefined ? { seq: FRONT, past: (lines[0]?.seq ?? 1) > 1 } : { seq, past: askedAfter(lines, seq) }
}

/** 순번을 모르는 파일의 자리를 만든 때로 찾는다. 그 뒤에 새로 시킨 말이 없으면 null(맨 끝) */
export function seqAt(lines: readonly Message[], made: string): number | null {
  const at = Date.parse(made)
  if (!lines.some((m) => m.role === 'user' && Date.parse(m.at) > at)) return null
  return lines.findLast((m) => Date.parse(m.at) <= at)?.seq ?? FRONT
}

/** 카드 자리(그 번째 덩이 아래, -1 은 맨 앞): 그 단계 뒤 첫 답 아래, 답보다 내 말이 먼저 왔으면 그 단계를 품은 덩이 아래, 순번을 모르면 맨 끝 */
export function cardSlots<T extends Made>(blocks: Block[], outputs: readonly T[]): Map<number, T[]> {
  const out = new Map<number, T[]>()
  const put = (i: number, p: T) => out.set(i, [...(out.get(i) ?? []), p])
  for (const p of outputs) {
    const seq = p.seq
    if (seq === FRONT) {
      put(-1, p)
      continue
    }
    let at = blocks.length - 1
    if (seq !== null) {
      const after = (roles: string[]) => blocks.findIndex((b) => b.kind === 'msg' && roles.includes(b.m.role) && b.m.seq > seq)
      const answer = after(['assistant'])
      // 서브에이전트 안의 단계는 덩이에 없어서 순번으로 품은 덩이를 찾는다
      const step = blocks.findLastIndex((b) => (b.kind === 'steps' ? b.items[0]! : b.m).seq <= seq)
      at = step >= 0 && after(['assistant', 'user']) !== answer ? step : answer >= 0 ? answer : step >= 0 ? step : at
    }
    if (at >= 0) put(at, p)
  }
  return out
}
