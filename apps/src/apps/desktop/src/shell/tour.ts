// 첫 실행 튜토리얼: 단계 목록과 상태(`<home>/tutorial.json`, b07 §4-3)
import * as React from 'react'
import { tutorialGet, tutorialSet, type TutorialState } from '../api'
import type { MsgKey } from '../i18n'
import { goPlace, type PlaceId } from './views'

export interface TourStep {
  id: string
  /** 비출 `data-tour`. null 이면 가운데 칸 */
  target: string | null
  /** 이 단계에서 열어 둘 자리. 설정을 연 채로 시작해도 대상이 보이게 모든 단계가 정한다 */
  view: PlaceId
  title: MsgKey
  body: MsgKey
}

export const TOUR_STEPS: TourStep[] = [
  { id: 'welcome', target: null, view: 'today', title: 'shell.tour_welcome_title', body: 'shell.tour_welcome_body' },
  { id: 'today', target: 'today-todo', view: 'today', title: 'shell.tour_today_title', body: 'shell.tour_today_body' },
  { id: 'turn', target: 'today-turn', view: 'today', title: 'shell.tour_turn_title', body: 'shell.tour_turn_body' },
  { id: 'float', target: 'float-composer', view: 'today', title: 'shell.tour_float_title', body: 'shell.tour_float_body' },
  { id: 'views', target: 'views', view: 'tasks', title: 'shell.tour_views_title', body: 'shell.tour_views_body' },
  { id: 'tasks', target: 'tasks-views', view: 'tasks', title: 'shell.tour_tasks_title', body: 'shell.tour_tasks_body' },
  { id: 'chatting', target: 'rooms-list', view: 'chatting', title: 'shell.tour_chatting_title', body: 'shell.tour_chatting_body' },
  { id: 'explorer', target: 'explorer', view: 'explorer', title: 'shell.tour_explorer_title', body: 'shell.tour_explorer_body' },
  { id: 'side', target: 'side-nav', view: 'explorer', title: 'shell.tour_side_title', body: 'shell.tour_side_body' },
  { id: 'status', target: 'heading-status', view: 'explorer', title: 'shell.tour_status_title', body: 'shell.tour_status_body' },
  { id: 'search', target: 'search', view: 'explorer', title: 'shell.tour_search_title', body: 'shell.tour_search_body' },
  { id: 'settings', target: 'settings', view: 'explorer', title: 'shell.tour_settings_title', body: 'shell.tour_settings_body' },
  { id: 'help', target: 'help', view: 'explorer', title: 'shell.tour_help_title', body: 'shell.tour_help_body' },
]

let state: TutorialState | null = null
const subs = new Set<() => void>()

function set(next: TutorialState | null, save = true) {
  state = next
  subs.forEach((f) => f())
  if (save && next) void tutorialSet(next).catch((e: unknown) => console.warn('tutorial save', e))
}

export const clampStep = (n: number) => Math.min(Math.max(0, Math.floor(n) || 0), TOUR_STEPS.length - 1)

/** 지금 보일 단계 번호. 보이지 않으면 null */
export function useTourStep(): number | null {
  const s = React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => subs.delete(f)
    },
    () => state,
  )
  return s?.state === 'pending' ? clampStep(s.step) : null
}

export async function loadTutorial(): Promise<void> {
  const s = await tutorialGet().catch(() => null)
  if (s?.state === 'pending') showStep(s.step)
  else set(s, false)
}

/** 단계로 가며 그 보기를 연다. 진행은 매번 저장한다 */
export function showStep(n: number): void {
  const step = clampStep(n)
  goPlace(TOUR_STEPS[step]!.view)
  set({ state: 'pending', step })
}

export const startTutorial = () => showStep(0)

/** 건너뛰기와 끝내기 모두 done (다시 보기는 도움말 · Settings → 일반) */
export function endTutorial(): void {
  set({ state: 'done', step: state?.step ?? 0 })
}

/** 플러그인 칸 안의 대상 자리 (칸이 `tour_rect` 로 알린 것, 셸 좌표) */
const frameRects = new Map<string, DOMRect>()

export function setFrameTourRect(target: string, rect: DOMRect | null): void {
  if (rect) frameRects.set(target, rect)
  else frameRects.delete(target)
}

export const locateInFrames = (target: string): DOMRect | null => frameRects.get(target) ?? null

export const tourTarget = (step: number | null): string | null => (step === null ? null : (TOUR_STEPS[step]?.target ?? null))
