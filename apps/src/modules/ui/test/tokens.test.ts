import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { contrast, parseHex } from '../src/lib/contrast'
import { ANSI_TOKENS, COLOR_TOKENS } from '../src/lib/tokens'

const css = readFileSync(join(import.meta.dirname, '../src/tokens.css'), 'utf8')

function block(selector: string): Record<string, string> {
  const start = css.indexOf(selector)
  const body = css.slice(css.indexOf('{', start) + 1, css.indexOf('}', start))
  const out: Record<string, string> = {}
  for (const m of body.matchAll(/--([\w-]+):\s*([^;]+);/g)) out[m[1]!] = m[2]!.trim()
  return out
}

const light = block('[data-theme="light"]')
const dark = block('[data-theme="dark"]')

describe('토큰', () => {
  it('라이트/다크 바탕 값', () => {
    expect(light.bg).toBe('#fafaf8')
    expect(dark.bg).toBe('#151110')
    expect(light.accent).toBe('#f54900')
    expect(dark.accent).toBe('#e07850')
    expect(dark.sidebar).toBe('color-mix(in srgb, #2a2827 35%, #151110)')
    expect(light.ink3).toBe('color-mix(in oklab, var(--ink2) 65%, var(--bg))')
  })

  it('목록의 모든 색 토큰이 두 테마에 있다', () => {
    for (const t of COLOR_TOKENS) {
      expect(light[t.name], `light ${t.name}`).toBeTruthy()
      expect(dark[t.name], `dark ${t.name}`).toBeTruthy()
    }
  })

  it('글자 토큰(ink/ink2/up/down · 터미널 색)은 bg·panel 위에서 AA 4.5:1 이상', () => {
    for (const th of [light, dark]) {
      for (const fg of ['ink', 'ink2', 'up', 'down', ...ANSI_TOKENS.map((c) => `ansi-${c}`)]) {
        for (const bg of ['bg', 'panel']) {
          const c = contrast(parseHex(th[fg]!), parseHex(th[bg]!))
          expect(c, `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5)
        }
      }
    }
  })

  it('정해 둔 대비 수치와 맞다', () => {
    expect(contrast(parseHex(light.ink!), parseHex(light.bg!))).toBeCloseTo(13.68, 1)
    expect(contrast(parseHex(dark.ink2!), parseHex(dark.bg!))).toBeCloseTo(7.66, 1)
  })

  it('초점 고리(ring)는 어느 바탕에서나 3:1 이상, 어두운 테마의 선과 칸은 바탕과 갈린다', () => {
    const on = (th: Record<string, string>, a: string, b: string) => contrast(parseHex(th[a]!), parseHex(th[b]!))
    for (const [name, th] of [['light', light], ['dark', dark]] as const) {
      for (const bg of ['bg', 'panel', 'tertiary']) expect(on(th, 'ring', bg), `${name} ring on ${bg}`).toBeGreaterThanOrEqual(3)
    }
    expect(on(dark, 'ring', 'panel')).toBeCloseTo(4.06, 1)
    expect(on(dark, 'line', 'panel')).toBeGreaterThan(1.25)
    expect(on(dark, 'line', 'bg')).toBeGreaterThan(1.4)
    expect(on(dark, 'input', 'panel')).toBeGreaterThan(1.4)
    expect(on(dark, 'tertiary', 'bg')).toBeGreaterThanOrEqual(1.2)
  })

  it('정적 검사: 원시 색 · 기본 팔레트 · ink3 글자 금지', () => {
    const out = execFileSync('node', [join(import.meta.dirname, '../scripts/check-tokens.mjs')], { encoding: 'utf8' })
    expect(out).toContain('통과')
  })
})
