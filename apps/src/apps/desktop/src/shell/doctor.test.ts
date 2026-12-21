import { describe, expect, it } from 'vitest'
import type { DoctorCheck } from '../api-types'
import { confirmed, failing } from './doctor'

const check = (name: string, ok: boolean, group = 'servers'): DoctorCheck => ({ group, name, ok, detail: '' })

describe('failing', () => {
  it('keeps only the checks that did not pass', () => {
    expect(failing([check('app server', true), check('memory server', false)]).map((c) => c.name)).toEqual(['memory server'])
  })
  it('leaves the AI CLIs to their own strip', () => {
    expect(failing([check('claude', false, 'cli'), check('agy', false, 'cli'), check('git', false, 'cli')]).map((c) => c.name)).toEqual(['git'])
  })
})

describe('confirmed', () => {
  const memory = check('memory server', false)

  it('does not report a check that failed only once', () => {
    expect(confirmed([], [memory])).toEqual([])
  })

  it('reports a check that failed twice in a row', () => {
    expect(confirmed([memory], [memory])).toEqual([memory])
  })

  it('forgets a failure once the check passes again', () => {
    expect(confirmed([memory], [])).toEqual([])
  })

  it('tells checks of the same name in different groups apart', () => {
    expect(confirmed([check('auth', false, 'slack')], [check('auth', false, 'linear')])).toEqual([])
  })
})
