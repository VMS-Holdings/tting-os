import { describe, expect, it } from 'vitest'
import { clampZoom, loadZoom, nextZoom, saveZoom, stepDown, stepUp, ZOOM_KEY, ZOOM_STEPS, zoomAction, zoomPct } from './zoom'

type Mod = 'meta' | 'ctrl' | 'none' | 'meta+alt'
const press = (mod: Mod, key: string) => ({
  key,
  code: key === '=' || key === '+' ? 'Equal' : key === '-' ? 'Minus' : key === '0' ? 'Digit0' : `Key${key.toUpperCase()}`,
  metaKey: mod === 'meta' || mod === 'meta+alt',
  ctrlKey: mod === 'ctrl',
  altKey: mod === 'meta+alt',
  shiftKey: key === '+',
})

function memory(init: Record<string, string> = {}) {
  const m = new Map(Object.entries(init))
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    map: m,
  }
}

// pairwise.mjs: modifier × key × current × focus. 포커스(입력칸 · 본문)는 판단에 쓰이지 않아야 한다 — 같은 결과여야 한다
const CASES: [Mod, string, number, 'body' | 'input', number | null][] = [
  ['meta', '=', 0.5, 'body', 0.67],
  ['meta', '+', 1, 'input', 1.1],
  ['meta', '-', 2, 'body', 1.75],
  ['meta', '0', 1.15, 'body', 1],
  ['meta', 'k', 1, 'body', null],
  ['ctrl', '=', 1, 'input', 1.1],
  ['ctrl', '+', 0.5, 'body', 0.67],
  ['ctrl', '-', 1.15, 'input', 1.1],
  ['ctrl', '0', 2, 'input', 1],
  ['ctrl', 'k', 0.5, 'input', null],
  ['none', '=', 2, 'body', null],
  ['none', '+', 1.15, 'input', null],
  ['none', '-', 0.5, 'body', null],
  ['none', '0', 1, 'body', null],
  ['none', 'k', 2, 'body', null],
  ['meta+alt', '=', 1.15, 'body', null],
  ['meta+alt', '+', 2, 'input', null],
  ['meta+alt', '-', 1, 'body', null],
  ['meta+alt', '0', 0.5, 'body', null],
  ['meta+alt', 'k', 1.15, 'body', null],
]

describe('zoom keys (pairwise)', () => {
  it.each(CASES)('%s %s at %s (%s) → %s', (mod, key, current, _focus, want) => {
    const a = zoomAction(press(mod, key))
    expect(a === null ? null : nextZoom(current, a)).toBe(want)
  })

  it('reads the physical key when the layout gives another character (e.g. Shift+= on some layouts)', () => {
    expect(zoomAction({ key: '÷', code: 'Equal', metaKey: true, ctrlKey: false, altKey: false, shiftKey: false })).toBe('in')
    expect(zoomAction({ key: '_', code: 'Minus', metaKey: true, ctrlKey: false, altKey: false, shiftKey: true })).toBe('out')
    expect(zoomAction({ key: '+', code: 'NumpadAdd', metaKey: false, ctrlKey: true, altKey: false, shiftKey: false })).toBe('in')
    expect(zoomAction({ key: '-', code: 'NumpadSubtract', metaKey: false, ctrlKey: true, altKey: false, shiftKey: false })).toBe('out')
    expect(zoomAction({ key: '0', code: 'Numpad0', metaKey: true, ctrlKey: false, altKey: false, shiftKey: false })).toBe('reset')
  })
})

describe('zoom steps', () => {
  it('steps are the browser-like list', () => {
    expect(ZOOM_STEPS).toEqual([0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2])
  })
  it('a level between steps goes to the next step in that direction', () => {
    expect(stepUp(1.15)).toBe(1.25)
    expect(stepDown(1.15)).toBe(1.1)
    expect(stepUp(0.3)).toBe(0.5)
    expect(stepDown(3)).toBe(2)
  })
  it('percent label rounds', () => {
    expect(zoomPct(0.67)).toBe(67)
    expect(zoomPct(1.1)).toBe(110)
  })
})

describe('zoom save · restore', () => {
  it('nothing saved → 100%', () => expect(loadZoom(memory())).toBe(1))
  it('saved value comes back', () => {
    const s = memory()
    saveZoom(s, 1.25)
    expect(s.map.get(ZOOM_KEY)).toBe('1.25')
    expect(loadZoom(s)).toBe(1.25)
  })
  it('100% removes the saved value', () => {
    const s = memory({ [ZOOM_KEY]: '1.5' })
    saveZoom(s, 1)
    expect(s.map.has(ZOOM_KEY)).toBe(false)
  })
  it.each(['abc', '', 'NaN', 'Infinity', '-1', '0'])('broken value %j → 100%', (v) => expect(loadZoom(memory({ [ZOOM_KEY]: v }))).toBe(1))
  it.each([
    ['9', 2],
    ['0.1', 0.5],
  ])('out-of-range %s is clamped to %s', (v, want) => expect(loadZoom(memory({ [ZOOM_KEY]: v }))).toBe(want))
  it('storage that throws (private mode) → 100% and no crash on save', () => {
    const bad = {
      getItem: () => {
        throw new Error('denied')
      },
      setItem: () => {
        throw new Error('denied')
      },
      removeItem: () => {
        throw new Error('denied')
      },
    }
    expect(loadZoom(bad)).toBe(1)
    expect(() => saveZoom(bad, 1.5)).not.toThrow()
  })
})

// 속성 시험: 고정 씨앗 난수로 넓은 범위를 훑는다
function rand(seed: number) {
  let s = seed
  return () => ((s = (s * 1103515245 + 12345) % 2 ** 31) / 2 ** 31)
}
const samples = (() => {
  const r = rand(42)
  const xs = [...ZOOM_STEPS, 0, -1, 10, 0.49, 2.01, 1.0000001]
  for (let i = 0; i < 500; i++) xs.push(r() * 4 - 0.5)
  return xs
})()

describe('zoom properties', () => {
  it('invariant: every result is a step within 50–200%', () => {
    for (const z of samples)
      for (const a of ['in', 'out', 'reset'] as const) {
        const n = nextZoom(z, a)
        expect(ZOOM_STEPS).toContain(n)
        expect(n).toBeGreaterThanOrEqual(0.5)
        expect(n).toBeLessThanOrEqual(2)
      }
  })
  it('invariant: clamp keeps the range and leaves in-range values alone', () => {
    for (const z of samples) {
      const c = clampZoom(z)
      expect(c).toBeGreaterThanOrEqual(0.5)
      expect(c).toBeLessThanOrEqual(2)
      if (z >= 0.5 && z <= 2) expect(c).toBe(z)
    }
  })
  it('monotonic: in never shrinks, out never grows', () => {
    for (const z of samples.map(clampZoom)) {
      expect(stepUp(z)).toBeGreaterThanOrEqual(z)
      expect(stepDown(z)).toBeLessThanOrEqual(z)
    }
  })
  it('round-trip: on a step below 200%, in then out returns to it (and out then in above 50%)', () => {
    for (const z of ZOOM_STEPS) {
      if (z < 2) expect(stepDown(stepUp(z))).toBe(z)
      if (z > 0.5) expect(stepUp(stepDown(z))).toBe(z)
    }
  })
  it('round-trip: save then load gives the same step', () => {
    for (const z of [...ZOOM_STEPS, ...samples.map(clampZoom)]) {
      const s = memory()
      saveZoom(s, z)
      expect(loadZoom(s)).toBe(z)
    }
  })
  it('idempotent: reset twice = reset once; in at 200% and out at 50% stay put', () => {
    for (const z of samples) expect(nextZoom(nextZoom(z, 'reset'), 'reset')).toBe(nextZoom(z, 'reset'))
    expect(stepUp(2)).toBe(2)
    expect(stepDown(0.5)).toBe(0.5)
  })
})
