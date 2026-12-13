import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { fromFiles, matchLanguage, resolveLanguage, translate, type Lang } from '../src/index'

const root = join(__dirname, '../../../../locales')

function load() {
  const files: Record<string, Record<string, string>> = {}
  for (const lang of readdirSync(root)) {
    if (lang.startsWith('_') || lang.endsWith('.json')) continue
    for (const f of readdirSync(join(root, lang))) files[`${lang}/${f}`] = JSON.parse(readFileSync(join(root, lang, f), 'utf8'))
  }
  return fromFiles(files)
}

describe('i18n', () => {
  it('matches languages like the Rust side', () => {
    expect(matchLanguage('zh-CN')).toBe('zh-Hans')
    expect(matchLanguage('pt-PT')).toBe('pt-BR')
    expect(matchLanguage('es-MX')).toBe('es')
    expect(matchLanguage('de')).toBeNull()
    expect(resolveLanguage(undefined, 'de-DE')).toBe('en')
  })

  it('formats the shared fixtures the same way as Rust', () => {
    const cases = JSON.parse(readFileSync(join(root, '_fixtures.json'), 'utf8')) as {
      lang: Lang
      message: string
      vars: Record<string, string | number>
      expect: string
    }[]
    for (const c of cases) {
      const got = translate({ [c.lang]: { k: c.message } }, c.lang, 'k', c.vars)
      expect(got, `${c.lang} ${c.message}`).toBe(c.expect)
    }
  })

  it('falls back to English then the key', () => {
    const m = load()
    expect(translate(m, 'ko', 'settings.title')).toBe('설정')
    expect(translate({ en: { 'a.b': 'B' } }, 'ja', 'a.b')).toBe('B')
    expect(translate(m, 'ja', 'no.such')).toBe('no.such')
  })
})
