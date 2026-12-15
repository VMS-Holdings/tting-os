import { describe, expect, it } from 'vitest'
import { eventScope, frameSrc, isShellKey, mergeEntries, slotTabs } from './model'

describe('plugins', () => {
  it('builds the per-plugin origin for each OS', () => {
    const f = { id: 'hello', entry: 'index.html', version: '0.1.1' }
    expect(frameSrc(f, 'macos-arm64')).toBe('tting-os-plugin://hello/index.html?v=0.1.1')
    expect(frameSrc(f, 'windows-x64')).toBe('http://tting-os-plugin.localhost/hello/index.html?v=0.1.1')
    expect(frameSrc({ ...f, entry: 'views/folder.html' }, 'macos-arm64', true)).toBe('/__plugin-ui/hello/views/folder.html?v=0.1.1')
    expect(frameSrc({ ...f, id: 'window', builtin: true }, 'windows-x64')).toBe('/plugin-ui/window/index.html?v=0.1.1')
  })

  it('adds views and swaps a replaced view only when chosen', () => {
    const v = (key: string, order: number, replaces: string | null = null) => {
      const [plugin = '', id = ''] = key.split('.')
      return { key, plugin, id, builtin: plugin === 'window', label: id, icon: null, order, replaces }
    }
    const items = [v('window.list', 10), v('window.board', 20), v('folders.folder', 40), v('other.list', 50, 'window.list')]
    expect(slotTabs({ items, chosen: {} }).map((x) => [x.tab.key, x.candidates.length])).toEqual([
      ['window.list', 1],
      ['window.board', 0],
      ['folders.folder', 0],
    ])
    expect(slotTabs({ items, chosen: { 'window.list': 'other.list' } })[0]?.tab.key).toBe('other.list')
  })

  it('passes only shell shortcuts up from a frame', () => {
    expect(isShellKey({ key: 'k', metaKey: true })).toBe(true)
    expect(isShellKey({ key: '2' })).toBe(true)
    expect(isShellKey({ key: 'z' })).toBe(true)
    expect(isShellKey({ key: 'c', metaKey: true })).toBe(false)
    expect(isShellKey({ key: 'a' })).toBe(false)
    expect(isShellKey({ key: '2', altKey: true })).toBe(false)
  })

  it('passes only events a plugin may read', () => {
    expect(eventScope('changed', 'tasks')).toBe('tasks:read')
    expect(eventScope('run', undefined)).toBe('runs:read')
    expect(eventScope('changed', 'settings')).toBeNull()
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
