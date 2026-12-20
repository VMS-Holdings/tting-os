import { describe, expect, it } from 'vitest'
import type { UpdateStatus } from '../api-types'
import { changesUrl, shown } from './update'

const status = (over: Partial<UpdateStatus>): UpdateStatus => ({ phase: 'idle', current: '0.1.49', version: null, percent: null, error: null, ...over })

describe('shown', () => {
  it('shows nothing until a newer version is found', () => {
    expect(shown(null)).toBeNull()
    expect(shown(status({}))).toBeNull()
    expect(shown(status({ phase: 'ready' }))).toBeNull()
  })

  it('shows a version being downloaded, waiting for a restart, or failed', () => {
    for (const phase of ['downloading', 'ready', 'failed'] as const) {
      expect(shown(status({ phase, version: '0.1.50' }))?.phase).toBe(phase)
    }
  })
})

describe('changesUrl', () => {
  it('compares the release tags of the two versions', () => {
    expect(changesUrl('0.1.49', '0.1.50')).toBe('https://github.com/VMS-Holdings/tting-task-manager/compare/app-v0.1.49...app-v0.1.50')
  })
})
