// 고정 자료 전송: 계약 모양 그대로 곧바로 답한다(같은 화면은 돌릴 때마다 같게 그려진다). 계약의 RPC 는 모두 고정 자료가 있어야 한다.
import type { RpcError } from '../api'

type Envelope = { ok: true; value: unknown } | { ok: false; error: RpcError }
import accounts from './accounts'
import app from './app'
import assistant from './assistant'
import chat from './chat'
import files from './files'
import find from './find'
import folders from './folders'
import jobs from './jobs'
import knowledge from './knowledge'
import dataIo from './data-io'
import lab from './lab'
import mail from './mail'
import messenger from './messenger'
import plugins from './plugins'
import projects from './projects'
import market from './market'
import './plugin-tools'
import note from './note'
import notes from './notes'
import runs from './runs'
import previews from './previews'
import skillhub from './skillhub'
import system from './system'
import topics from './topics'
import trigger from './trigger'
import work from './work'
import { FixtureError, type Handlers } from './types'

const handlers = { ...app, ...assistant, ...files, ...find, ...folders, ...projects, ...chat, ...topics, ...runs, ...previews, ...knowledge, ...note, ...notes, ...trigger, ...system, ...work, ...jobs, ...accounts, ...messenger, ...mail, ...plugins, ...market, ...skillhub, ...lab, ...dataIo } satisfies Required<Handlers>
const table = handlers as Record<string, ((a: unknown) => unknown) | undefined>

/** `?fail=note.tree,app.capture`: 적은 RPC 가 실패한 상태 (오류 화면을 보는 데 쓴다) */
const failing = new Set(new URLSearchParams(globalThis.location?.search ?? '').get('fail')?.split(',') ?? [])

async function one(method: string, args: unknown): Promise<Envelope> {
  const h = table[method]
  if (!h) {
    console.warn(`[fixture] unregistered RPC: ${method}`)
    return { ok: false, error: { code: 'not_found', key: 'server.error.unknown_method', vars: { method }, message: `RPC ${method}` } }
  }
  if (failing.has(method)) return { ok: false, error: { code: 'unavailable', message: 'error sending request' } }
  try {
    // 화면이 자료를 고쳐도 고정 자료가 오염되지 않게 복사
    return { ok: true, value: structuredClone(await h(args ?? {})) }
  } catch (e) {
    if (e instanceof FixtureError) return { ok: false, error: { code: e.code, key: e.key, vars: e.vars, message: e.message } }
    return { ok: false, error: { code: 'internal', message: String(e) } }
  }
}

export const fixtureTransport = {
  call: one,
  batch: async (calls: { method: string; args: unknown }[]) => ({ results: await Promise.all(calls.map((c) => one(c.method, c.args))) }),
}
