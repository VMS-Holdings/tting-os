// 화면 언어. 바꾸면 재시작 없이 모든 화면 · 트레이 · 요청 헤더가 따라간다 (06 §7).
import * as React from 'react'
import { fromFiles, resolveLanguage, translate, type Lang, type Vars } from '@tting-os/i18n'
import { setErrorTranslator, setRequestLanguage, shell } from './api'

const files = import.meta.glob<Record<string, string>>('../../../../locales/*/*.json', { eager: true, import: 'default' })
const messages = fromFiles(files)

let current: Lang = resolveLanguage(null, typeof navigator !== 'undefined' ? navigator.language : null)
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

/** 문구 키 `<ns>.<key>` (apps/locales/<lang>/<ns>.json) */
export type MsgKey = string

export function t(key: MsgKey, vars?: Vars): string {
  return translate(messages, current, key, vars)
}

export function useT(): typeof t {
  const [, force] = React.useReducer((x: number) => x + 1, 0)
  React.useEffect(() => {
    subs.add(force)
    return () => {
      subs.delete(force)
    }
  }, [])
  return t
}

apply(current)
setErrorTranslator(t)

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
