import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { keyText } from './hotkey'
import { SHORTCUTS } from './shortcuts'

describe('hotkey', () => {
  it('writes the keys of the app the way each keyboard names them', () => {
    const pc: [string, string][] = [
      ['⌘', 'Ctrl'],
      ['⌘K', 'Ctrl+K'],
      ['⌘,', 'Ctrl+,'],
      ['⌘↵', 'Ctrl+↵'],
      ['⌘⌫', 'Ctrl+Backspace'],
      ['`⇧Enter` · `⌘[` · `⌥←`', '`Shift+Enter` · `Ctrl+[` · `Alt+←`'],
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
