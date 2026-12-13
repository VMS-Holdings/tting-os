// @tting-os/i18n — 화면 문구 (설계서 06). Rust `tting-os-i18n` 과 같은 `apps/locales/<lang>/<ns>.json` 을 읽는다.
import { IntlMessageFormat } from 'intl-messageformat'

export type Lang = 'en' | 'ja' | 'zh-Hans' | 'ko' | 'es' | 'fr' | 'pt-BR'
export const LANGS: Lang[] = ['en', 'ja', 'zh-Hans', 'ko', 'es', 'fr', 'pt-BR']
export const BASE: Lang = 'en'

/** 각 언어의 자기 이름 (언어 고르기 목록에 그 언어로 보인다). */
export const LANG_NAMES: Record<Lang, string> = {
  en: 'English',
  ja: '日本語',
  'zh-Hans': '简体中文',
  ko: '한국어',
  es: 'Español',
  fr: 'Français',
  'pt-BR': 'Português (Brasil)',
}

export type Vars = Record<string, string | number | boolean | null | undefined>
/** lang → "ns.key" → 원문 */
export type Messages = Record<string, Record<string, string>>

/** `{ "en/common.json": {...} }` 모양(Vite `import.meta.glob`)을 카탈로그로 바꾼다. */
export function fromFiles(files: Record<string, Record<string, string>>): Messages {
  const out: Messages = {}
  for (const [path, obj] of Object.entries(files)) {
    const m = /([^/]+)\/([^/]+)\.json$/.exec(path)
    if (!m) continue
    const [, lang, ns] = m as unknown as [string, string, string]
    if (lang.startsWith('_')) continue
    const dst = (out[lang] ??= {})
    for (const [k, v] of Object.entries(obj)) if (typeof v === 'string') dst[`${ns}.${k}`] = v
  }
  return out
}

/** 아무 BCP 47 태그를 7개 중 가장 가까운 것으로 (06 §1). */
export function matchLanguage(tag: string | null | undefined): Lang | null {
  const t = (tag ?? '').trim().replace(/_/g, '-')
  if (!t) return null
  const exact = LANGS.find((l) => l.toLowerCase() === t.toLowerCase())
  if (exact) return exact
  const primary = t.toLowerCase().split('-')[0]
  const pick = primary === 'zh' ? 'zh-Hans' : primary === 'pt' ? 'pt-BR' : primary
  return LANGS.find((l) => l === pick) ?? null
}

/** 설정 → OS(브라우저) 언어 → en */
export function resolveLanguage(configured?: string | null, system?: string | null): Lang {
  return matchLanguage(configured) ?? matchLanguage(system) ?? BASE
}

const cache = new Map<string, IntlMessageFormat>()

/** 번역한다. 그 언어에 없으면 en, 그래도 없으면 키 그대로. */
export function translate(messages: Messages, lang: Lang, key: string, vars?: Vars): string {
  let src = messages[lang]?.[key]
  let used: Lang = lang
  if (src === undefined) {
    src = messages[BASE]?.[key]
    used = BASE
  }
  if (src === undefined) return key
  const ck = `${used}\u0000${src}`
  let f = cache.get(ck)
  if (!f) {
    try {
      f = new IntlMessageFormat(src, used, undefined, { ignoreTag: true })
    } catch {
      return src
    }
    cache.set(ck, f)
  }
  try {
    return String(f.format(vars as Record<string, string | number>))
  } catch {
    return src
  }
}
