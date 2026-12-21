import { afterEach, describe, expect, it, vi } from 'vitest'
import { CallError, errorText, pluginErrorText, setErrorTranslator } from '../api'
import { refLabel } from '../parts/task-source'

const MESSAGES: Record<string, string> = {
  'server.error.unknown_method': 'This version of the app doesn’t have that feature ({method}).',
  'common.error_not_found': 'It could not be found.',
  'common.error_invalid': 'Check what you entered.',
  'common.state.timed_out': 'It took too long.',
}
const translate = (key: string, vars?: Record<string, string | number>) => (MESSAGES[key] ?? key).replace(/\{(\w+)\}/g, (_, k: string) => String(vars?.[k] ?? ''))

describe('오류 글', () => {
  afterEach(() => vi.restoreAllMocks())

  it('문구 키가 있으면 그 글, 없으면 코드에 맞는 말을 쓰고 서버 원문은 화면에 내지 않는다', () => {
    setErrorTranslator(translate)
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    expect(errorText(new CallError({ code: 'not_found', key: 'server.error.unknown_method', vars: { method: 'app.nope' }, message: 'not found: RPC app.nope' }))).toBe('This version of the app doesn’t have that feature (app.nope).')
    expect(errorText(new CallError({ code: 'not_found', message: 'not found: task #01M9WXH7FP1E7FC664HR9GQ6BR' }))).toBe('It could not be found.')
    expect(errorText(new CallError({ code: 'timeout', message: '25s' }))).toBe('It took too long.')
    expect(warn).toHaveBeenCalledTimes(2)
  })

  it('입력이 틀린 오류는 무엇이 틀렸는지 뒤에 붙인다', () => {
    setErrorTranslator(translate)
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    expect(errorText(new CallError({ code: 'invalid', message: 'unknown status: later' }))).toBe('Check what you entered. (unknown status: later)')
  })

  it('플러그인이 낸 오류는 감싸지 않고, 앱이 낸 오류는 앱의 말로 바꾼다', () => {
    setErrorTranslator(translate)
    vi.spyOn(console, 'warn').mockImplementation(() => {})
    expect(pluginErrorText(new CallError({ code: 'invalid', message: 'data.error.no_file' }))).toBe('data.error.no_file')
    expect(pluginErrorText(new CallError({ code: 'not_found', key: 'server.error.unknown_method', vars: { method: 'x' }, message: 'not found: x' }))).toBe('This version of the app doesn’t have that feature (x).')
    expect(pluginErrorText(new CallError({ code: 'timeout', message: '25s' }))).toBe('It took too long.')
  })

  it('모르는 코드와 다른 오류는 그 글 그대로', () => {
    setErrorTranslator(translate)
    expect(errorText(new CallError({ code: 'weird', message: 'something else' }))).toBe('something else')
    expect(errorText(new Error('boom'))).toBe('boom')
    expect(errorText('plain')).toBe('plain')
  })
})

describe('화면에 적는 할 일 번호', () => {
  it('짧은 번호만 적고, 사람이 읽을 수 없는 긴 id 는 적지 않는다', () => {
    expect(refLabel('#T1001')).toBe('#T1001')
    expect(refLabel('#01M9WXH7FP1E7FC664HR9GQ6BR')).toBeNull()
    expect(refLabel(null)).toBeNull()
  })
})
