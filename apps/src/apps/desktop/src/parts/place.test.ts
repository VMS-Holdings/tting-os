import { describe, expect, it } from 'vitest'
import { nameFrom, placeName, projectStateKey, runRequestTask, tildePath } from './place'

describe('일할 곳', () => {
  it('사용자 홈 아래 경로만 ~ 로 줄인다', () => {
    expect(tildePath('/Users/alex/.tting/workspace/acme/project/web/git', '/Users/alex/.tting')).toBe('~/.tting/workspace/acme/project/web/git')
    expect(tildePath('/Users/alex/code/web', '/Users/alex/.tting')).toBe('~/code/web')
    expect(tildePath('/Users/alexander/x', '/Users/alex/.tting')).toBe('/Users/alexander/x')
    expect(tildePath('/tmp/dev-home/workspace', '/tmp/dev-home'), '개발 홈은 그대로').toBe('/tmp/dev-home/workspace')
    expect(tildePath('/x', undefined)).toBe('/x')
  })
  it('project 이름과 준비 상태', () => {
    expect(placeName({ project: 'acme/광고 정산' })).toBe('광고 정산')
    expect(placeName({ project: null })).toBeNull()
    expect(projectStateKey('ready')).toBeNull()
    expect(projectStateKey('preparing')).toBe('explorer.project_preparing')
    expect(projectStateKey('failed')).toBe('explorer.project_failed')
  })
  it('새 Run 승인 카드에서만 할 일을 읽는다', () => {
    expect(runRequestTask('run_request', { ref: '#T1', note: 'x' })).toBe('#T1')
    expect(runRequestTask('mcp__tting-task-manager__run_request', { task: '#T2' })).toBe('#T2')
    expect(runRequestTask('Bash', { ref: '#T1' })).toBeNull()
    expect(runRequestTask('run_request', null)).toBeNull()
  })
  it('주소 · 경로에서 project 이름을 딴다', () => {
    expect(nameFrom('https://github.com/acme/landing.git')).toBe('landing')
    expect(nameFrom('git@github.com:acme/web.git')).toBe('web')
    expect(nameFrom('/Users/alex/code/ads-api/')).toBe('ads-api')
    expect(nameFrom('')).toBe('')
  })
})
