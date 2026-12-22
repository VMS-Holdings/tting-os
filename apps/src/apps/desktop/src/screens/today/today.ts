// 오늘 화면의 계산: 「내 차례」 줄 수 · 확인할 지식 묶음 · 일정 시각 · 시작하기 단계.
import type { AgendaItem, KnowledgeConflict, KnowledgePending, StartState, StartStep } from '../../api-types'
import { shellAction } from '../../shell/actions'
import { CONNECTIONS, go } from '../../shell/nav'

/** 「내 차례」에 처음 보이는 줄 수. 나머지는 더보기 */
export const TURN_SHOWN = 5
/** 충돌은 하루 이만큼만 묻는다 */
const MAX_CONFLICTS = 2

/** 확인할 지식: 저장된 지식과 어긋나 사람이 골라야 하는 것만. 「내 차례」의 건수와 묶음이 같은 것을 센다 */
export const toCheck = (d: KnowledgePending | undefined): KnowledgeConflict[] => (d?.conflicts ?? []).slice(0, MAX_CONFLICTS)

/** 출처 주소에서 사이트 이름만. 주소가 아니면(`memory:<id>`) 보이지 않는다 */
export function sourceSite(source: string | null): string {
  try {
    return source ? new URL(source).hostname.replace(/^www\./, '') : ''
  } catch {
    return ''
  }
}

export function page<T>(list: T[], shown: number): { head: T[]; rest: number } {
  return { head: list.slice(0, shown), rest: Math.max(0, list.length - shown) }
}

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
