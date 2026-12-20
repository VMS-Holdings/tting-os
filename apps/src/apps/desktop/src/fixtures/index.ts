// 고정 자료 전송: 계약 모양 그대로 답한다. 등록되지 않은 RPC 는 not_found (화면이 계약 밖 이름을 부르면 드러난다).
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
import disk from './disk'
import lab from './lab'
import mail from './mail'
import plugins from './plugins'
import projects from './projects'
import market from './market'
import note from './note'
import notes from './notes'
import runs from './runs'
import previews from './previews'
import skillhub from './skillhub'
import system from './system'
import trigger from './trigger'
import work from './work'
import { FixtureError, type Handlers } from './types'

const handlers: Handlers = { ...disk, ...app, ...assistant, ...files, ...find, ...folders, ...projects, ...chat, ...runs, ...previews, ...knowledge, ...note, ...notes, ...trigger, ...system, ...work, ...jobs, ...accounts, ...mail, ...plugins, ...market, ...skillhub, ...lab, ...dataIo }
const table = handlers as Record<string, ((a: unknown) => unknown) | undefined>

const delay = (ms: number) => new Promise((r) => setTimeout(r, ms))

async function one(method: string, args: unknown): Promise<Envelope> {
  await delay(60 + Math.random() * 80)
  const h = table[method]
  if (!h) {
    console.warn(`[fixture] unregistered RPC: ${method}`)
    return { ok: false, error: { code: 'not_found', key: 'server.error.unknown_method', vars: { method }, message: `RPC ${method}` } }
  }
  try {
    // 화면이 자료를 고쳐도 고정 자료가 오염되지 않게 복사
    return { ok: true, value: structuredClone(await h(args ?? {})) }
  } catch (e) {
    if (e instanceof FixtureError) return { ok: false, error: { code: e.code, message: e.message } }
    return { ok: false, error: { code: 'internal', message: String(e) } }
  }
}

export const fixtureTransport = {
  call: one,
  batch: async (calls: { method: string; args: unknown }[]) => ({ results: await Promise.all(calls.map((c) => one(c.method, c.args))) }),
}
