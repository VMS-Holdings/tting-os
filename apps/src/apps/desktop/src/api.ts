// 서버 RPC. Tauri 안에서는 invoke, 브라우저 개발(VITE_TTING_OS_LIVE=1)에서는 Vite 프록시로 실제 서버를 부른다.
import { invoke } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export interface RpcError {
  code: string
  key?: string
  vars?: Record<string, string | number>
  message: string
}

export class CallError extends Error {
  constructor(public readonly error: RpcError) {
    super(error.message)
  }
}

type Envelope = { ok: true; value: unknown } | { ok: false; error: RpcError }

let lang = 'en'
/** 요청 헤더 언어 (서버가 오류 문구를 이 언어로 만든다). */
export function setRequestLanguage(l: string) {
  lang = l
}

export async function call<T>(method: string, args: Record<string, unknown> = {}): Promise<T> {
  let env: Envelope
  if (inTauri) {
    env = await invoke<Envelope>('tting_os_call', { method, args })
  } else {
    const r = await fetch('/agent/call', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'x-tting-os-lang': lang },
      body: JSON.stringify({ method, args }),
    })
    env = (await r.json()) as Envelope
  }
  if (env.ok) return env.value as T
  throw new CallError(env.error)
}

/** 데스크톱 쪽 명령. 브라우저에서는 아무것도 하지 않는다. */
export async function shell<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T | undefined> {
  if (!inTauri) return undefined
  return invoke<T>(cmd, args)
}

export interface ServerEvent {
  kind: string
  data: Record<string, unknown>
}

export function onServerEvent(f: (e: ServerEvent) => void): () => void {
  if (!inTauri) return () => {}
  let un: UnlistenFn | undefined
  void listen<ServerEvent>('tting-os://event', (e) => f(e.payload)).then((u) => (un = u))
  return () => un?.()
}

export function onWatchdog(f: (state: string) => void): () => void {
  if (!inTauri) return () => {}
  let un: UnlistenFn | undefined
  void listen<string>('tting-os://watchdog', (e) => f(e.payload)).then((u) => (un = u))
  return () => un?.()
}

// settings.get 결과
export type ThemePref = 'system' | 'light' | 'dark'
export interface SettingsView {
  raw: string
  revision: string
  paths: { home: string; config: string; vault: string; workspace: string; logs: string }
  dev_home: boolean
  language: string
  language_configured: string | null
  languages: string[]
  theme: ThemePref
  autostart: boolean
  ports: { app: number; memory: number }
  db: { mode: 'embedded' | 'external'; port: number; external: { host: string; port: number; user: string; database_prefix: string } }
  providers: Record<string, { mode: string }>
  secrets: { key: string; kind: string; set: boolean }[]
  keyring_available: boolean
  version: string
  platform: string
}
