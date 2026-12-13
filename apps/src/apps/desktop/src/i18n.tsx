// 화면 언어. 바꾸면 재시작 없이 모든 화면 · 트레이 · 요청 헤더가 따라간다 (06 §7).
import * as React from 'react'
import { fromFiles, resolveLanguage, translate, type Lang, type Vars } from '@tting-os/i18n'
import { setRequestLanguage, shell } from './api'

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

export function t(key: string, vars?: Vars): string {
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
