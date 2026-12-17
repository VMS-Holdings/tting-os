// 프롬프트/스킬 테스트의 순수 계산: 네 번의 점수와 점 그림의 눈금. 평균과 가장 가까운 것은 서버가 정한다.
import type { LabBench, LabCell, LabRun } from '../../api-types'

/** 후보 × 모델 × 문제마다 되풀이하는 횟수 */
export const TURNS = 4

const mean = (n: number[]): number => n.reduce((a, b) => a + b, 0) / n.length

/** 한 번에 문제를 모두 푼 점수의 평균. 채점하지 못한 것이 있는 번은 뺀다 */
export const turnScores = (c: Pick<LabCell, 'runs'>): number[] =>
  Array.from({ length: TURNS }, (_, t) => c.runs.filter((r) => r.turn === t))
    .filter((r) => r.length > 0 && r.every((x) => x.score !== null))
    .map((r) => Math.round(mean(r.map((x) => x.score!))))

export const cellOf = (b: LabBench, candidate: string, model: string): LabCell | undefined => b.cells.find((c) => c.candidate === candidate && c.model === model)

/** 점 그림의 왼쪽 끝: 모든 점과 목표가 들어가는 10 단위 */
export const floorOf = (b: Pick<LabBench, 'target' | 'cells'>): number => Math.max(0, Math.floor((Math.min(b.target, ...b.cells.flatMap(turnScores)) - 4) / 10) * 10)
export const at = (score: number, floor: number): number => ((Math.min(100, Math.max(floor, score)) - floor) / (100 - floor)) * 100

export const runOf = (c: Pick<LabCell, 'runs'>, caseId: string, turn: number): LabRun | undefined => c.runs.find((r) => r.case === caseId && r.turn === turn)
