import { describe, expect, it } from 'vitest'
import { frameSrc, mergeEntries } from './model'

describe('plugins', () => {
  it('builds the per-plugin origin for each OS', () => {
    const f = { id: 'hello', entry: 'index.html', version: '0.1.1' }
    expect(frameSrc(f, 'macos-arm64')).toBe('tting-os-plugin://hello/index.html?v=0.1.1')
    expect(frameSrc(f, 'windows-x64')).toBe('http://tting-os-plugin.localhost/hello/index.html?v=0.1.1')
  })

  it('merges catalog and installed plugins, built-in first category', () => {
    const entries = mergeEntries(
      [
        { id: 'window', name: 'Window', builtin: true, installed: true },
        { id: 'hello', name: 'Hello', installed: true, category: 'developer', version: '0.1.0' },
      ],
      {
        items: [
          { id: 'hello', name: 'Hello', description: 'd', category: 'developer', publisher: null, channel: 'stable', latest: '0.1.1', size: 1, available: true, platforms: [], installed: '0.1.0' },
          { id: 'daily_article', name: 'Daily', description: 'd', category: 'productivity', publisher: null, channel: 'stable', latest: '0.1.1', size: 1, available: true, platforms: [], installed: null },
        ],
        delisted: [],
        registry: { repo: 'r' },
      },
    )
    expect(entries.map((e) => [e.id, e.category, !!e.installed, !!e.catalog])).toEqual([
      ['hello', 'developer', true, true],
      ['daily_article', 'productivity', false, true],
      ['window', 'builtin', true, false],
    ])
  })
})
