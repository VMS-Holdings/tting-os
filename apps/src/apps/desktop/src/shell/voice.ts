// 보이스 모드의 듣기. 앱 창에서는 데스크톱이 마이크를 듣고 이 컴퓨터에서 글로 바꿔 `tting-task-manager://voice` 로 알려 준다.
// 브라우저(고정 자료 · 시험)에는 마이크가 없다: 들은 것은 창의 `tting-task-manager-voice` 이벤트로 넣고, 주소의 `?voice=missing` 이면 모델을 받기 전이다.
import { inTauri, onShellEvent, shell } from '../api'
import type { MsgKey } from '../i18n'

export type VoiceEvent =
  /** 말소리 크기 0..1. 말소리가 없으면 0 */
  | { kind: 'level'; value: number }
  | { kind: 'speech'; on: boolean }
  /** 끝난 말 하나를 받아쓴 글 */
  | { kind: 'final'; text: string }
  | { kind: 'model'; done: number; total: number }
  | { kind: 'state'; listening: boolean }
  | { kind: 'error'; key: string }

export interface VoiceStatus {
  model: { name: string; present: boolean; bytes: number; downloading: { done: number; total: number } | null }
  listening: boolean
}

const BROWSER_EVENT = 'tting-task-manager-voice'
const SIM_BYTES = 574_926_293
const SIM_STEP_MS = 120

const listeners = new Set<(e: VoiceEvent) => void>()
const emit = (e: VoiceEvent) => listeners.forEach((f) => f(e))
let wired = false
const sim: VoiceStatus = {
  model: { name: 'large-v3-turbo-q5_0', present: typeof location === 'undefined' || new URLSearchParams(location.search).get('voice') !== 'missing', bytes: SIM_BYTES, downloading: null },
  listening: false,
}

export function onVoice(cb: (e: VoiceEvent) => void): () => void {
  listeners.add(cb)
  if (!wired) {
    wired = true
    if (inTauri) void onShellEvent<VoiceEvent>('tting-task-manager://voice', emit)
    else window.addEventListener(BROWSER_EVENT, (e) => emit((e as CustomEvent<VoiceEvent>).detail))
  }
  return () => {
    listeners.delete(cb)
  }
}

export async function voiceStatus(): Promise<VoiceStatus> {
  return (inTauri && (await shell<VoiceStatus>('voice_status'))) || { ...sim, model: { ...sim.model } }
}

export async function voiceDownload(): Promise<void> {
  if (inTauri) return void (await shell('voice_model_download'))
  if (sim.model.present || sim.model.downloading) return
  for (let done = 0; done <= SIM_BYTES; done += SIM_BYTES / 4) {
    sim.model.downloading = { done, total: SIM_BYTES }
    emit({ kind: 'model', done, total: SIM_BYTES })
    await new Promise((r) => setTimeout(r, SIM_STEP_MS))
  }
  sim.model = { ...sim.model, present: true, downloading: null }
  emit({ kind: 'model', done: SIM_BYTES, total: SIM_BYTES })
}

/** 듣기 시작. 못 하면 까닭의 문구 키를 던진다 */
export async function voiceStart(language: string): Promise<void> {
  if (inTauri) {
    try {
      await shell('voice_start', { language })
    } catch (e) {
      throw voiceError(e)
    }
    return
  }
  if (!sim.model.present) throw 'voice.error.model_missing' satisfies MsgKey
  sim.listening = true
  emit({ kind: 'state', listening: true })
}

export async function voiceStop(): Promise<void> {
  if (inTauri) return void (await shell('voice_stop'))
  if (!sim.listening) return
  sim.listening = false
  emit({ kind: 'state', listening: false })
}

/** 데스크톱이 준 오류 `{ key }` 나 이벤트의 키를 문구 키로 */
export function voiceError(e: unknown): MsgKey {
  const key = typeof e === 'string' ? e : (e as { key?: unknown } | null)?.key
  return typeof key === 'string' && key.startsWith('voice.error.') ? (key as MsgKey) : 'voice.error.unknown'
}

const DOWNLOAD_ERRORS: MsgKey[] = ['voice.error.download_failed', 'voice.error.model_corrupt', 'voice.error.model_unwritable', 'voice.error.model_missing']
/** 모델을 받다가 난 오류인가 (다시 받으면 된다) */
export const isDownloadError = (key: MsgKey): boolean => DOWNLOAD_ERRORS.includes(key)

/** 받은 만큼을 0..100 으로 */
export const percentOf = (p: { done: number; total: number }): number => (p.total > 0 ? Math.min(100, Math.floor((p.done / p.total) * 100)) : 0)
