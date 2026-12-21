import { describe, expect, it, vi } from 'vitest'
import type { AgendaItem, KnowledgeCandidate, KnowledgeConflict, StartState, TurnItem } from '../../api-types'
import { handleShellActions } from '../../shell/actions'
import { peekRoute } from '../../shell/nav'
import { openTurns } from '../../parts/closed-turns'
import { agendaDetail, CHECK_SHOWN, isPast, openSetupStep, page, setupProgress, toCheck } from './today'

const candidate = (id: string) => ({ id, title: id }) as KnowledgeCandidate
const conflict = (id: string) => ({ id, title: id }) as KnowledgeConflict
const event = (o: Partial<AgendaItem>): AgendaItem => ({ title: 'e', start: '2026-12-15T01:00:00Z', end: null, all_day: false, location: null, calendar: null, url: null, people: [], more_people: 0, ...o })

describe('today', () => {
  it('counts the same knowledge the list shows: two conflicts at most, then candidates', () => {
    const many = Array.from({ length: 100 }, (_, i) => candidate(`K${i}`))
    const c = toCheck({ candidates: many, conflicts: [conflict('C1'), conflict('C2'), conflict('C3')] })
    expect([c.conflicts, c.candidates, c.entries.length]).toEqual([2, 100, 102])
    expect(c.entries.slice(0, 3).map((e) => e.kind)).toEqual(['conflict', 'conflict', 'candidate'])
    const first = page(c.entries, CHECK_SHOWN)
    expect([first.head.length, first.rest]).toEqual([5, 97])
    expect(page(c.entries, 200).rest).toBe(0)
    expect(toCheck(undefined).entries).toEqual([])
  })

  it('keeps knowledge waiting over a week apart from what My turn counts', () => {
    const stale = { count: 536, candidates: [candidate('K1'), candidate('K2')] }
    const c = toCheck({ candidates: [candidate('K3')], conflicts: [], stale })
    expect([c.candidates, c.entries.length]).toEqual([1, 1])
    expect(c.stale).toEqual(stale)
    expect(toCheck({ candidates: [], conflicts: [] }).stale).toEqual({ count: 0, candidates: [] })
  })

  it('drops the finish questions closed in this visit', () => {
    const turn = (subject: string) => ({ subject }) as TurnItem
    expect(openTurns([turn('task:T1:finish'), turn('mail:O1')], ['task:T1:finish@']).map((t) => t.subject)).toEqual(['mail:O1'])
    expect(openTurns(undefined, [])).toEqual([])
  })

  it('dims events that are over and never an all-day one', () => {
    const now = new Date('2026-12-15T03:00:00Z').getTime()
    expect(isPast(event({ end: '2026-12-15T02:00:00Z' }), now)).toBe(true)
    expect(isPast(event({ end: '2026-12-15T04:00:00Z' }), now)).toBe(false)
    expect(isPast(event({}), now)).toBe(true)
    expect(isPast(event({ all_day: true, end: '2026-12-15T02:00:00Z' }), now)).toBe(false)
  })

  it('writes who comes and where under an event', () => {
    expect(agendaDetail(event({ people: ['Sarah', 'Mike'], more_people: 3, location: '3F' }))).toBe('Sarah, Mike +3 · 3F')
    expect(agendaDetail(event({ location: 'Zoom' }))).toBe('Zoom')
    expect(agendaDetail(event({}))).toBe('')
  })

  const s = (steps: StartState['steps']): StartState => ({ show: true, steps, model: null, installed: [] })

  it('points at the first step left', () => {
    expect(setupProgress(s({ connect: false, model: false, task: false, folder: false }))).toEqual({ done: 0, next: 'model' })
    expect(setupProgress(s({ connect: false, model: true, task: false, folder: false }))).toEqual({ done: 1, next: 'connect' })
    expect(setupProgress(s({ connect: true, model: true, task: false, folder: true }))).toEqual({ done: 3, next: 'task' })
    expect(setupProgress(s({ connect: true, model: true, task: true, folder: true }))).toEqual({ done: 4, next: null })
  })

  it('opens the task composer and the new project window without leaving Today', () => {
    vi.stubGlobal('window', { location: { hash: '' }, history: { state: null, replaceState: () => {} } })
    const asked: string[] = []
    handleShellActions((a) => asked.push(a))
    const fresh = s({ connect: false, model: false, task: false, folder: false })
    openSetupStep('model', fresh)
    openSetupStep('task', fresh)
    openSetupStep('folder', fresh)
    expect(asked).toEqual(['cli_setup', 'new_task', 'new_project'])
    expect(peekRoute()).toEqual({ screen: 'today' })
    openSetupStep('connect', fresh)
    expect(peekRoute()).toEqual({ screen: 'tasks' })
    openSetupStep('connect', s({ ...fresh.steps, task: true }))
    expect(peekRoute()).toEqual({ screen: 'settings', tab: 'connections' })
    vi.unstubAllGlobals()
  })
})
