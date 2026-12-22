import { describe, expect, it } from 'vitest'
import type { CliState } from '../api-types'
import { desktopOnly, installCommand, modelReady, noneReady, phaseOf } from './clis'

const cli = (id: CliState['id'], over: Partial<CliState> = {}): CliState => ({ id, installed: true, desktop: false, signed_in: true, account: null, can_login: true, waiting: false, ...over })

describe('AI CLI 준비', () => {
  it('없음 → 로그인 필요 → 준비됨', () => {
    expect(phaseOf(cli('claude', { installed: false, signed_in: false }))).toBe('missing')
    expect(phaseOf(cli('claude', { signed_in: false }))).toBe('login')
    expect(phaseOf(cli('claude'))).toBe('ready')
  })
  it('데스크탑 앱만 있는 것은 CLI 가 없을 때만 그렇다', () => {
    expect(desktopOnly(cli('claude', { installed: false, signed_in: false, desktop: true }))).toBe(true)
    expect(desktopOnly(cli('claude', { installed: false, signed_in: false }))).toBe(false)
    expect(desktopOnly(cli('claude', { desktop: true }))).toBe(false)
  })
  it('하나라도 로그인했으면 준비된 것이고, 아직 모르면 없다고 하지 않는다', () => {
    expect(noneReady(undefined)).toBe(false)
    expect(noneReady([cli('claude', { signed_in: false }), cli('agy')])).toBe(false)
    expect(noneReady([cli('claude', { signed_in: false }), cli('agy', { installed: false, signed_in: false })])).toBe(true)
  })
  it('모델마다 제 CLI 를 본다', () => {
    const list = [cli('claude'), cli('agy', { signed_in: false })]
    expect(modelReady(list, 'claude-opus-5-5')).toBe(true)
    expect(modelReady(list, 'agy:gemini-4')).toBe(false)
    expect(modelReady(undefined, 'claude-opus-5-5')).toBe(false)
    expect(modelReady(list, null)).toBe(false)
  })
  it('Windows 는 PowerShell 명령을 돌린다', () => {
    expect(installCommand('claude', 'windows-x64')).toBe('irm https://claude.ai/install.ps1 | iex')
    expect(installCommand('agy', 'macos-arm64')).toBe('curl -fsSL https://antigravity.google/cli/install.sh | bash')
    expect(installCommand('claude', 'linux-x64')).toMatch(/^curl /)
  })
})
