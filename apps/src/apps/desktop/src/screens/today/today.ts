// 오늘 화면의 계산: 「내 차례」 줄 수 · 확인할 지식 묶음 · 일정 시각 · 시작하기 단계.
import type { AgendaItem, KnowledgeCandidate, KnowledgeConflict, KnowledgePending, KnowledgeStale, StartState, StartStep, TurnItem } from '../../api-types'
import { shellAction } from '../../shell/actions'
import { CONNECTIONS, go } from '../../shell/nav'

/** 「내 차례」에 처음 보이는 줄 수. 나머지는 더보기 */
export const TURN_SHOWN = 5
/** 「확인할 지식」에 처음 보이는 수와 더보기 한 번에 늘어나는 수 */
export const CHECK_SHOWN = 5
export const CHECK_MORE = 20
/** 충돌은 하루 이만큼만 묻는다 */
const MAX_CONFLICTS = 2

export type CheckEntry = { kind: 'conflict'; item: KnowledgeConflict } | { kind: 'candidate'; item: KnowledgeCandidate }

/** 확인할 지식: 충돌 먼저, 그다음 후보. 「내 차례」의 건수와 묶음이 같은 것을 센다. 7일 넘게 기다린 후보(stale)는 따로 둔다 */
export function toCheck(d: KnowledgePending | undefined): { entries: CheckEntry[]; conflicts: number; candidates: number; stale: KnowledgeStale } {
  const conflicts = (d?.conflicts ?? []).slice(0, MAX_CONFLICTS)
  const candidates = d?.candidates ?? []
  return {
    entries: [...conflicts.map((item) => ({ kind: 'conflict' as const, item })), ...candidates.map((item) => ({ kind: 'candidate' as const, item }))],
    conflicts: conflicts.length,
    candidates: candidates.length,
    stale: d?.stale ?? { count: 0, candidates: [] },
  }
}

export function page<T>(list: T[], shown: number): { head: T[]; rest: number } {
  return { head: list.slice(0, shown), rest: Math.max(0, list.length - shown) }
}

/** 이번에 닫은 「끝낼까요?」는 빼고 */
export const openTurns = (items: TurnItem[] | undefined, dismissed: readonly string[]): TurnItem[] => (items ?? []).filter((i) => !dismissed.includes(i.subject))

/** 「내 차례」의 메신저 메시지가 나갈 곳: `kakaotalk` · `slack` · `teams` */
export const messengerOf = (i: TurnItem): string => i.subject.split(':')[0]!

/** 일정이 지났는가 (끝이 없으면 시작 시각) */
export const isPast = (e: AgendaItem, now = Date.now()): boolean => !e.all_day && new Date(e.end ?? e.start).getTime() <= now

export function agendaDetail(e: AgendaItem): string {
  const people = e.people.length ? `${e.people.join(', ')}${e.more_people > 0 ? ` +${e.more_people}` : ''}` : ''
  return [people, e.location].filter(Boolean).join(' · ')
}

export const SETUP_STEPS: readonly StartStep[] = ['model', 'connect', 'task', 'folder']

export function setupProgress(s: StartState): { done: number; next: StartStep | null } {
  return { done: SETUP_STEPS.filter((k) => s.steps[k]).length, next: SETUP_STEPS.find((k) => !s.steps[k]) ?? null }
}

/** 단계 단추: AI CLI 는 준비 화면을, 할 일 가져오기는 할 일 화면의 안내를 연다(할 일이 이미 있으면 안내가 없어 설정으로 간다). 첫 할 일 · 작업 폴더는 오늘 화면에 있는 채로 입력칸 · 「새 프로젝트」 창을 연다 */
const OPEN: Record<StartStep, (s: StartState) => void> = {
  model: () => shellAction('cli_setup'),
  connect: (s) => go(s.steps.task ? CONNECTIONS : { screen: 'tasks' }),
  task: () => shellAction('new_task'),
  folder: () => shellAction('new_project'),
}

export const openSetupStep = (k: StartStep, s: StartState): void => OPEN[k](s)
