import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'
import { clampStep, TOUR_STEPS } from './tour'

const src = fileURLToPath(new URL('..', import.meta.url))
const shell = JSON.parse(readFileSync(new URL('../../../../../locales/en/shell.json', import.meta.url), 'utf8')) as Record<string, string>

function sources(dir: string, out: string[] = []): string[] {
  for (const n of readdirSync(dir)) {
    const p = join(dir, n)
    if (statSync(p).isDirectory()) sources(p, out)
    else if (n.endsWith('.tsx')) out.push(readFileSync(p, 'utf8'))
  }
  return out
}

describe('첫 실행 튜토리얼', () => {
  it('단계마다 문구가 있고 비출 요소가 화면 코드에 있다', () => {
    const code = sources(src).join('\n')
    expect(new Set(TOUR_STEPS.map((s) => s.id)).size).toBe(TOUR_STEPS.length)
    for (const s of TOUR_STEPS) {
      expect(shell[s.title.replace('shell.', '')], s.title).toBeTruthy()
      expect(shell[s.body.replace('shell.', '')], s.body).toBeTruthy()
      if (s.target) expect(code, s.target).toContain(`data-tour="${s.target}"`)
    }
  })
  it('오늘에서 시작해 탭 셋을 보이고, 탭마다 그 화면을 연다', () => {
    expect(TOUR_STEPS.slice(0, 8).map((s) => [s.id, s.view])).toEqual([
      ['welcome', 'today'],
      ['today', 'today'],
      ['turn', 'today'],
      ['float', 'today'],
      ['views', 'tasks'],
      ['tasks', 'tasks'],
      ['chatting', 'chatting'],
      ['explorer', 'explorer'],
    ])
    expect(TOUR_STEPS.slice(8).map((s) => s.id)).toEqual(['side', 'status', 'search', 'settings', 'help'])
    expect(TOUR_STEPS.slice(8).every((s) => s.view === 'explorer')).toBe(true)
  })
  it('단계 제목은 언어마다 옮겨져 있다 (영어 제목을 대소문자만 바꿔 두지 않는다)', () => {
    const locales = new URL('../../../../../locales/', import.meta.url)
    const { base, required } = JSON.parse(readFileSync(new URL('languages.json', locales), 'utf8')) as { base: string; required: string[] }
    const same = new Set((JSON.parse(readFileSync(new URL('_untranslated.json', locales), 'utf8')) as { keys: string[] }).keys)
    for (const lang of required.filter((l) => l !== base)) {
      const dict = JSON.parse(readFileSync(new URL(`${lang}/shell.json`, locales), 'utf8')) as Record<string, string>
      for (const s of TOUR_STEPS.filter((x) => !same.has(x.title))) {
        const key = s.title.replace('shell.', '')
        expect(dict[key]!.toLowerCase(), `${lang} ${s.title}`).not.toBe(shell[key]!.toLowerCase())
      }
    }
  })
  it('저장된 단계는 범위 안으로 맞춘다', () => {
    expect(clampStep(-3)).toBe(0)
    expect(clampStep(2.7)).toBe(2)
    expect(clampStep(99)).toBe(TOUR_STEPS.length - 1)
    expect(clampStep(Number.NaN)).toBe(0)
  })
})
