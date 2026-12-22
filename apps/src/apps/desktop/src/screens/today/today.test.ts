import { describe, expect, it, vi } from 'vitest'
import type { AgendaItem, KnowledgeCandidate, KnowledgeConflict, StartState, TurnItem } from '../../api-types'
import { handleShellActions } from '../../shell/actions'
import { peekRoute } from '../../shell/nav'
import { openTurns } from '../../parts/closed-turns'
import { agendaDetail, isPast, openSetupStep, setupProgress, sourceSite, toCheck } from './today'

const candidate = (id: string) => ({ id, title: id }) as KnowledgeCandidate
const conflict = (id: string) => ({ id }) as KnowledgeConflict
const event = (o: Partial<AgendaItem>): AgendaItem => ({ title: 'e', start: '2026-12-15T01:00:00Z', end: null, all_day: false, location: null, calendar: null, url: null, people: [], more_people: 0, ...o })

describe('today', () => {
  it('asks about two conflicts a day at most and never about knowledge that only waits to be saved', () => {
    const waiting = Array.from({ length: 100 }, (_, i) => candidate(`K${i}`))
    expect(toCheck({ candidates: waiting, conflicts: [conflict('C1'), conflict('C2'), conflict('C3')] }).map((c) => c.id)).toEqual(['C1', 'C2'])
    expect(toCheck({ candidates: waiting, conflicts: [] })).toEqual([])
    expect(toCheck(undefined)).toEqual([])
  })

  it('names the site a piece of knowledge came from, and nothing when the source is not an address', () => {
    expect(sourceSite('https://www.notion.so/acme/data-retention')).toBe('notion.so')
    expect(sourceSite('https://acme.slack.com/archives/C02/p1701')).toBe('acme.slack.com')
    expect(sourceSite('memory:M2001')).toBe('')
    expect(sourceSite(null)).toBe('')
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

  const s = (steps: StartState['steps']): StartState => ({ show: true, steps, model: null, installed: [], desktop: [] })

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
