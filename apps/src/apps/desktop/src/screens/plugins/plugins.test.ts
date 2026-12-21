import { describe, expect, it } from 'vitest'
import { existsSync, readFileSync } from 'node:fs'
import WINDOW from '../../../../../plugins/window/plugin.json'
import { ACTION_SCOPES, type Entry, eventScope, frameSrc, installState, isShellKey, mergeEntries, openMethods, SCOPE_METHODS, slotTabs } from './model'

describe('plugins', () => {
  it('builds the per-plugin origin for each OS', () => {
    const f = { id: 'hello', entry: 'index.html', version: '0.1.1' }
    expect(frameSrc(f, 'macos-arm64')).toBe('tting-task-manager-plugin://hello/index.html?v=0.1.1')
    expect(frameSrc(f, 'windows-x64')).toBe('http://tting-task-manager-plugin.hello.localhost/index.html?v=0.1.1')
    const origins = ['hello', 'customer_service'].map((id) => new URL(frameSrc({ ...f, id }, 'windows-x64')).origin)
    expect(origins).toEqual(['http://tting-task-manager-plugin.hello.localhost', 'http://tting-task-manager-plugin.customer_service.localhost'])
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
    for (const key of ['=', '+', '-', '0']) expect(isShellKey({ key, metaKey: true })).toBe(true)
    expect(isShellKey({ key: '-' })).toBe(false)
    expect(isShellKey({ key: 'a' })).toBe(false)
    expect(isShellKey({ key: '2', altKey: true })).toBe(false)
  })

  it('passes only events a plugin may read', () => {
    expect(eventScope('changed', 'tasks')).toBe('tasks:read')
    expect(eventScope('run', undefined)).toBe('runs:read')
    expect(eventScope('changed', 'settings')).toBe('models:read')
    expect(eventScope('changed', 'people')).toBe('people:read')
    expect(eventScope('changed', 'accounts')).toBe('today:read')
    expect(eventScope('changed', 'vaults')).toBeNull()
  })

  it('shows the install button as in progress only for the plugin being installed', () => {
    const entry = (id: string, available: boolean) => ({ id, name: id, description: '', category: 'other', catalog: { available } }) as unknown as Entry
    expect(installState(entry('hello', true), null)).toBe('ready')
    expect(installState(entry('hello', true), 'hello')).toBe('installing')
    expect(installState(entry('hello', true), 'daily_article')).toBe('ready')
    expect(installState(entry('hello', false), null)).toBe('unavailable')
    expect(installState({ id: 'local', name: 'local', description: '', category: 'other' }, null)).toBe('unavailable')
  })

  it('merges catalog and installed plugins', () => {
    const entries = mergeEntries(
      [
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
    ])
  })

  it('keeps the scope table in step with the server', () => {
    const rust = readFileSync(new URL('../../../../../modules/plugins/src/access.rs', import.meta.url), 'utf8')
    const table = rust.slice(rust.indexOf('const SCOPES'), rust.indexOf('/// 사람이 눌러야 하는 동작'))
    const server: Record<string, string[]> = {}
    for (const m of table.matchAll(/\(\s*"([a-z]+:[a-z]+)",\s*&\[([^\]]*)\]/g)) server[m[1]!] = [...m[2]!.matchAll(/"([a-z_.]+)"/g)].map((x) => x[1]!)
    expect(server).toEqual(SCOPE_METHODS)
    const actions = rust.slice(rust.indexOf('pub const ACTIONS'), rust.indexOf('/// 설치만으로는'))
    expect([...actions.matchAll(/"([a-z_.]+)"/g)].map((x) => x[1])).toEqual(ACTION_SCOPES)
    const en = JSON.parse(readFileSync(new URL('../../../../../../locales/en/plugins.json', import.meta.url), 'utf8')) as Record<string, string>
    for (const scope of [...Object.keys(SCOPE_METHODS), ...ACTION_SCOPES]) expect(en[`scope.${scope.replace(/[:.]/g, '_')}`], scope).toBeTruthy()
  })

  it('opens every RPC the built-in window screens call', () => {
    const src = (rel: string) => new URL(`../../${rel}`, import.meta.url)
    const api = readFileSync(src('api.ts'), 'utf8')
    const methods = new Set([...api.matchAll(/^\s+'([a-z_]+\.[a-z_]+)': \[/gm)].map((m) => m[1]!))
    const seen = new Set<string>()
    const used = new Set<string>()
    const walk = (file: URL) => {
      if (seen.has(file.href)) return
      seen.add(file.href)
      const text = readFileSync(file, 'utf8')
      for (const m of text.matchAll(/'([a-z_]+\.[a-z_]+)'/g)) if (methods.has(m[1]!)) used.add(m[1]!)
      for (const m of text.matchAll(/(?:from |import\()'(\.[^']+)'/g)) {
        const next = [`${m[1]}.ts`, `${m[1]}.tsx`].map((x) => new URL(x, file)).find((u) => existsSync(u))
        if (next && !/\/(api|i18n|api-types)\.ts$/.test(next.pathname)) walk(next)
      }
    }
    walk(src('plugins/window/screens.ts'))
    walk(src('plugins/window/WindowView.tsx'))
    const open = openMethods(WINDOW.permissions.app)
    expect([...used].filter((m) => !open.has(m))).toEqual([])
    expect(used.has('app.today')).toBe(true)
    expect(open.has('settings.get')).toBe(false)
  })
})
