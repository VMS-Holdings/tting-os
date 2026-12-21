import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { keycaps, keyText, shortcutOf } from './hotkey'
import { SHORTCUTS } from './shortcuts'

const press = (code: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) =>
  shortcutOf({ code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods })

describe('hotkey', () => {
  it('writes the pressed keys in one order', () => {
    expect(press('Space', { altKey: true })).toBe('Alt+Space')
    expect(press('KeyK', { metaKey: true, shiftKey: true, ctrlKey: true })).toBe('Ctrl+Shift+Cmd+K')
    expect(press('Digit7', { ctrlKey: true, altKey: true })).toBe('Ctrl+Alt+7')
    expect(press('F5')).toBe('F5')
  })

  it('waits for a full shortcut', () => {
    expect(press('AltLeft', { altKey: true })).toBeNull()
    expect(press('KeyK')).toBeNull()
    expect(press('KeyK', { shiftKey: true })).toBeNull()
    expect(press('Escape', { altKey: true })).toBeNull()
  })

  it('shows the keys the way the OS names them', () => {
    expect(keycaps('Alt+Space', true)).toEqual(['⌥', 'Space'])
    expect(keycaps('Ctrl+Shift+Cmd+Comma', true)).toEqual(['⌃', '⇧', '⌘', ','])
    expect(keycaps('Ctrl+Alt+Space', false)).toEqual(['Ctrl', 'Alt', 'Space'])
    expect(keycaps('Cmd+ArrowUp', false)).toEqual(['Win', '↑'])
    expect(keycaps('', true)).toEqual([])
  })

  it('writes the keys of the app the way each keyboard names them', () => {
    const pc: [string, string][] = [
      ['⌘', 'Ctrl'],
      ['⌘K', 'Ctrl+K'],
      ['⌘,', 'Ctrl+,'],
      ['⌘↵', 'Ctrl+↵'],
      ['⌘⌫', 'Ctrl+Backspace'],
      ['`⇧Enter` · `⌘[` · `⌥Space`', '`Shift+Enter` · `Ctrl+[` · `Ctrl+Alt+Space`'],
      ['⌘+ / ⌘- / ⌘0', 'Ctrl++ / Ctrl+- / Ctrl+0'],
      ['Help (⌘/)', 'Help (Ctrl+/)'],
      ['Enter · N · ↑', 'Enter · N · ↑'],
    ]
    for (const [mac, other] of pc) {
      expect(keyText(mac, true)).toBe(mac)
      expect(keyText(mac, false)).toBe(other)
    }
  })

  const MAC_ONLY = /[⌃⌥⇧⌘⌫]/

  it('leaves no Mac key in the help list, the messages and the guides on Windows and Linux', () => {
    const files = import.meta.glob<string>(['../../../../../locales/*/*.json', '../../../../../docs/*/index*.md'], { query: '?raw', eager: true, import: 'default' })
    const texts = [...SHORTCUTS.flatMap((s) => s.keys), ...Object.values(files)]
    expect(texts.length).toBeGreaterThan(100)
    expect(texts.filter((x) => MAC_ONLY.test(x)).length).toBeGreaterThan(20)
    expect(texts.map((x) => keyText(x, false)).filter((x) => MAC_ONLY.test(x))).toEqual([])
  })

  it('shows a key on a screen only through keyText', () => {
    const src = join(import.meta.dirname, '..')
    const raw = readdirSync(src, { recursive: true, encoding: 'utf8' })
      .filter((f) => /\.tsx?$/.test(f) && !/\.test\.|shell.(hotkey|shortcuts)\.ts$/.test(f))
      .flatMap((f) => readFileSync(join(src, f), 'utf8').split('\n').map((line) => ({ f, line })))
      .filter(({ line }) => MAC_ONLY.test(line.replace(/\/\/.*|\/\*.*|^\s*\*.*/, '')) && !line.includes('keyText('))
    expect(raw).toEqual([])
  })
})
