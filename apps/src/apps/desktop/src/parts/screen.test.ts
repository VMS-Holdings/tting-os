import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, it } from 'vitest'

const read = (p: string) => readFileSync(fileURLToPath(new URL(p, import.meta.url)), 'utf8')

/** 화면 등록표 · 보기 칸 · 설정이 여는 화면 파일 */
function screenFiles(): string[] {
  const out = ['../screens/settings/SettingsScreen.tsx']
  for (const [file, dir] of [['../screens/registry.ts', '../screens/'], ['../plugins/window/screens.ts', '../plugins/window/']] as const)
    for (const m of read(file).matchAll(/from '(\.[^']+Screen)'|import\('(\.[^']+Screen)'\)/g)) out.push(`${dir}${m[1] ?? m[2]}.tsx`)
  return out
}

describe('화면 틀', () => {
  it('모든 화면이 Screen · TaskScreen 부품으로 틀을 잡고 머리 줄을 따로 그리지 않는다', () => {
    const files = screenFiles()
    expect(files.length).toBeGreaterThanOrEqual(14)
    for (const f of files) {
      const code = read(f)
      expect(code, f).toMatch(/<(?:Task)?Screen\b|\? Screen : TaskScreen\b/)
      expect(code, f).not.toMatch(/<header\b/)
      expect(code, f).not.toMatch(/\bFloat(?:Dock|Composer|Input)\b|\bTaskComposer\b/)
    }
  })
  it('제목 줄 높이와 떠 있는 입력의 크기는 디자인 시스템의 이름으로만 정한다', () => {
    const theme = read('../../../../modules/ui/src/theme.css')
    for (const name of ['screen-head', 'screen-x', 'float', 'float-gap', 'float-line', 'float-text', 'float-files', 'float-clear']) expect(theme, name).toContain(`--spacing-${name}:`)
    const frame = read('../../../../modules/ui/src/components/layout.tsx')
    expect(frame).toContain('h-screen-head')
    expect(frame).not.toMatch(/min-h-12 items-end/)
  })
})
