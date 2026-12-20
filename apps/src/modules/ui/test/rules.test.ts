import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

/** 화면 파일 하나를 임시 폴더에 두고 check-tokens 를 돌린 결과 */
function check(file: string, code: string): string {
  const root = mkdtempSync(join(tmpdir(), 'rules-'))
  const path = join(root, 'apps/desktop/src', file)
  mkdirSync(join(path, '..'), { recursive: true })
  writeFileSync(path, code)
  const r = spawnSync('node', [join(import.meta.dirname, '../scripts/check-tokens.mjs'), root], { encoding: 'utf8' })
  rmSync(root, { recursive: true })
  return r.status === 0 ? '' : r.stderr
}

describe('화면 규칙', () => {
  it('화면이 머리 줄을 직접 그리면 실패한다', () => {
    expect(check('screens/x/XScreen.tsx', '<header className="flex">')).toContain('머리 줄')
  })
  it('화면이 입력을 띄우거나 아래쪽 띠를 그리면 실패한다', () => {
    expect(check('screens/x/XScreen.tsx', "import { FloatComposer } from '@tting-task-manager/ui'")).toContain('떠 있는 입력은 셸만')
    expect(check('screens/x/XScreen.tsx', '<div className="absolute bottom-float-gap" />')).toContain('떠 있는 입력은 셸만')
    expect(check('screens/x/XScreen.tsx', "import { Button, Composer } from '@tting-task-manager/ui'")).toContain('대화 입력칸')
    expect(check('screens/x/XScreen.tsx', '<div className="sticky bottom-0 border-t border-line" />')).toContain('아래에 붙은 띠')
    expect(check('screens/x/XScreen.tsx', '<div className="absolute inset-x-0 bottom-2 flex" />')).toContain('아래에 붙은 띠')
  })
  it('화면이 칸 머리나 할 일 줄을 손으로 그리면 실패한다', () => {
    expect(check('screens/x/XScreen.tsx', '<div className="flex h-11 items-center border-b border-line px-4">')).toContain('PaneHead')
    expect(check('screens/x/XScreen.tsx', "<div className={cn('border-y h-9', on)}>")).toContain('PaneHead')
    expect(check('screens/x/XScreen.tsx', '<div className="min-h-10 border-b border-line">')).toBe('')
    expect(check('screens/x/XScreen.tsx', '<ListRow leading={<StatusIcon status={i.status} />} />')).toContain('TaskRow')
    expect(check('parts/task.tsx', '<ListRow leading={<StatusIcon status={i.status} />} />')).toBe('')
  })
  it('셸의 떠 있는 입력과 화면 구석의 단추는 그대로 둔다', () => {
    expect(check('shell/FloatInput.tsx', "import { FloatComposer, FloatDock } from '@tting-task-manager/ui'")).toBe('')
    expect(check('screens/x/XScreen.tsx', '<div className="absolute right-3 bottom-3 flex" />')).toBe('')
  })
})
