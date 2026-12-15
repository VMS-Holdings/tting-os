import { describe, expect, it } from 'vitest'
import { keycaps, shortcutOf } from './hotkey'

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
})
