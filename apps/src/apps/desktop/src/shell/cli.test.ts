import { describe, expect, it } from 'vitest'
import CASES from './cli-cases.json'
import { blankIn, isCli, isDangerous, parseCommand } from './cli'

// src-tauri/src/cli.rs 의 시험도 cli-cases.json 을 읽는다
describe('CLI 명령 줄', () => {
  it('낱말로 나누고 앞의 tting-task-manager 를 뗀다', () => {
    for (const [line, want] of CASES.split) expect(parseCommand(line as string), line as string).toEqual(want)
  })
  it('되돌리기 어려운 명령을 알아본다', () => {
    for (const d of CASES.danger) expect(isDangerous(d), d).toBe(true)
    for (const s of CASES.safe) expect(isDangerous(s), s).toBe(false)
  })
  it('tting-task-manager 명령만 콘솔에서 돌린다', () => {
    expect(isCli('tting-task-manager health')).toBe(true)
    expect(isCli('claude mcp add x -- tting-task-manager mcp')).toBe(false)
    expect(isCli('tting-task-manager-app-server')).toBe(false)
  })
  it('앱 이름이 바뀌기 전의 명령 이름으로 쳐도 같은 명령이다', () => {
    const old = 'tting-os kg rebuild' // keep-legacy-name
    expect(isCli(old)).toBe(true)
    expect(parseCommand(old)).toEqual(['kg', 'rebuild'])
    expect(isDangerous(old)).toBe(true)
  })
  it('채울 자리를 찾는다', () => {
    const line = `tting-task-manager work inspect '{"target":"<id>"}'`
    expect(line.slice(...blankIn(line)!)).toBe('<id>')
    expect(blankIn('tting-task-manager health')).toBeNull()
  })
})
