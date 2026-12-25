// 화면 언어. 바꾸면 재시작 없이 모든 화면 · 트레이 · 요청 헤더가 따라간다.
import * as React from 'react'
import { fromFiles, LANGS, resolveLanguage, translate, type Lang, type Vars } from '@tting-task-manager/i18n'
import { setErrorTranslator, setRequestLanguage, shell } from './api'
import { keyText } from './shell/hotkey'
import type en_assistant from '../../../../locales/en/assistant.json'
import type en_batch from '../../../../locales/en/batch.json'
import type en_chat from '../../../../locales/en/chat.json'
import type en_common from '../../../../locales/en/common.json'
import type en_docs from '../../../../locales/en/docs.json'
import type en_explorer from '../../../../locales/en/explorer.json'
import type en_graph from '../../../../locales/en/graph.json'
import type en_help from '../../../../locales/en/help.json'
import type en_mail from '../../../../locales/en/mail.json'
import type en_market from '../../../../locales/en/market.json'
import type en_note from '../../../../locales/en/note.json'
import type en_notes from '../../../../locales/en/notes.json'
import type en_people from '../../../../locales/en/people.json'
import type en_plugins from '../../../../locales/en/plugins.json'
import type en_roles from '../../../../locales/en/roles.json'
import type en_search from '../../../../locales/en/search.json'
import type en_server from '../../../../locales/en/server.json'
import type en_settings from '../../../../locales/en/settings.json'
import type en_shell from '../../../../locales/en/shell.json'
import type en_skillhub from '../../../../locales/en/skillhub.json'
import type en_lab from '../../../../locales/en/lab.json'
import type en_store from '../../../../locales/en/store.json'
import type en_tasks from '../../../../locales/en/tasks.json'
import type en_today from '../../../../locales/en/today.json'
import type en_tools from '../../../../locales/en/tools.json'
import type en_trigger from '../../../../locales/en/trigger.json'
import type en_voice from '../../../../locales/en/voice.json'
import type en_work from '../../../../locales/en/work.json'

const files = import.meta.glob<Record<string, string>>('../../../../locales/*/*.json', { eager: true, import: 'default' })
const messages = fromFiles(files, keyText)

let current: Lang = resolveLanguage(null, navigator.language)
const subs = new Set<() => void>()

function apply(l: Lang) {
  current = l
  document.documentElement.lang = l
  setRequestLanguage(l)
  subs.forEach((f) => f())
}

export function getLang(): Lang {
  return current
}

/** 서버가 정한 언어로 맞춘다 (settings.get 의 language). */
export function setLang(l: string) {
  const next = resolveLanguage(l, null)
  if (next !== current) {
    apply(next)
    void shell('set_language', { language: next })
  }
}

/** 셸에 알리지 않고 이 문서만 맞춘다 (내장 window 보기 칸은 init 의 lang 을 따른다) */
export function setFrameLang(l: string) {
  const next = resolveLanguage(l, null)
  if (next !== current) apply(next)
}

type Catalog = { assistant: typeof en_assistant; batch: typeof en_batch; chat: typeof en_chat; common: typeof en_common; docs: typeof en_docs; explorer: typeof en_explorer; graph: typeof en_graph; help: typeof en_help; lab: typeof en_lab; mail: typeof en_mail; market: typeof en_market; note: typeof en_note; notes: typeof en_notes; people: typeof en_people; plugins: typeof en_plugins; roles: typeof en_roles; search: typeof en_search; server: typeof en_server; settings: typeof en_settings; shell: typeof en_shell; skillhub: typeof en_skillhub; store: typeof en_store; tasks: typeof en_tasks; today: typeof en_today; tools: typeof en_tools; trigger: typeof en_trigger; voice: typeof en_voice; work: typeof en_work }
/** 문구 키 `<ns>.<key>`: en 파일에 있는 키만 (오타는 타입 오류) */
export type MsgKey = { [N in keyof Catalog]: `${N}.${Extract<keyof Catalog[N], string>}` }[keyof Catalog]

export function t(key: MsgKey, vars?: Vars): string {
  return translate(messages, current, key, vars)
}

/** 문구 하나의 모든 언어 글 (이름으로 찾기) */
export const inAllLanguages = (key: MsgKey): string[] => LANGS.map((l) => translate(messages, l, key))

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

/** 서버 · 매니페스트가 정한 키(오류 key · 알림 · 제공자 이름 · 서버 값으로 고르는 키). 없으면 키 그대로 */
export function tKey(key: string, vars?: Vars): string {
  return translate(messages, current, key, vars)
}

export const useLang = (): Lang => React.useSyncExternalStore(subscribe, getLang)

export function useT(): typeof t {
  useLang()
  return t
}

apply(current)
setErrorTranslator(tKey)

export function ago(iso: string | null | undefined, now = Date.now()): string {
  if (!iso) return ''
  const m = Math.round((now - new Date(iso).getTime()) / 60000)
  if (m < 1) return t('common.just_now')
  if (m < 60) return t('common.minutes_ago', { n: m })
  if (m < 60 * 24) return t('common.hours_ago', { n: Math.round(m / 60) })
  return t('common.days_ago', { n: Math.round(m / 1440) })
}

const DAY_MS = 86_400_000

export function ymd(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

export const localDay = (offset = 0): string => ymd(new Date(Date.now() + offset * DAY_MS))
/** 그 시각의 이 컴퓨터 날짜 */
export const dayOf = (iso: string): string => ymd(new Date(iso))

/** 날짜 짧게 (앱 언어 형식) · 시각 (14:05) */
export function shortDate(iso: string | null | undefined): string {
  if (!iso) return ''
  const d = new Date(iso.length === 10 ? `${iso}T00:00:00` : iso)
  return d.toLocaleDateString(current, { month: 'numeric', day: 'numeric' })
}
export function hhmm(iso: string | null | undefined): string {
  if (!iso) return ''
  const d = new Date(iso)
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

/** 오늘이면 시각만, 아니면 날짜와 시각 (한도 초기화 시각) */
export function dayTime(iso: string): string {
  return new Date(iso).toDateString() === new Date().toDateString() ? hhmm(iso) : `${shortDate(iso)} ${hhmm(iso)}`
}
