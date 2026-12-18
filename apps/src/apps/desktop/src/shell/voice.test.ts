import { describe, expect, it } from 'vitest'
import { isDownloadError, percentOf, voiceError } from './voice'

describe('voice', () => {
  it('데스크톱이 준 오류와 이벤트의 키를 문구 키로 바꾼다', () => {
    expect(voiceError({ code: 'forbidden', key: 'voice.error.mic_denied', message: 'microphone access is not allowed' })).toBe('voice.error.mic_denied')
    expect(voiceError('voice.error.mic_lost')).toBe('voice.error.mic_lost')
    expect(voiceError({ code: 'internal', message: 'boom' })).toBe('voice.error.unknown')
    expect(voiceError('settings.menu.assistant')).toBe('voice.error.unknown')
    expect(voiceError(null)).toBe('voice.error.unknown')
  })
  it('모델을 받다가 난 오류만 다시 받게 한다', () => {
    expect(isDownloadError('voice.error.download_failed')).toBe(true)
    expect(isDownloadError('voice.error.model_missing')).toBe(true)
    expect(isDownloadError('voice.error.mic_lost')).toBe(false)
  })
  it('받은 만큼', () => {
    expect([0, 287_020_597, 574_041_194, 574_041_195].map((done) => percentOf({ done, total: 574_041_195 }))).toEqual([0, 49, 99, 100])
    expect(percentOf({ done: 0, total: 0 })).toBe(0)
  })
})
