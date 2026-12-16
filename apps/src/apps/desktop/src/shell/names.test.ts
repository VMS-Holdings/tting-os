import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { SIDE_EXPLORER, SIDE_EXTENSIONS, VIEWS } from './views'

const LOCALES = new URL('../../../../../locales/', import.meta.url)
const read = (path: string) => JSON.parse(readFileSync(new URL(path, LOCALES), 'utf8')) as Record<string, string>
const LANGS = (read('languages.json') as unknown as { required: string[] }).required
const text = (lang: string, key: string) => {
  const [file, ...rest] = key.split('.')
  return read(`${lang}/${file}.json`)[rest.join('.')]
}

/** 화면마다 [탭 · 사이드바 항목 · 화면 제목] 문구 키 */
const SAME: Record<string, string[]> = {
  tasks: ['shell.nav_tasks', 'tasks.title'],
  plugins: ['shell.nav_plugins', 'plugins.title', 'plugins.tab_plugins'],
  skills: ['shell.nav_skills', 'skillhub.title', 'skillhub.tab_skills'],
  market: ['shell.nav_market', 'market.title'],
  help: ['shell.nav_help', 'help.title'],
  settings: ['shell.nav_settings', 'settings.title'],
  chats: ['shell.nav_chats', 'work.area_chat'],
  ...Object.fromEntries(SIDE_EXPLORER.filter((s) => s !== 'tasks' && s !== 'chats').map((s) => [s, [`shell.nav_${s}`, `${s}.title`]])),
}

describe('화면 이름', () => {
  it('탭 · 사이드바 항목 · 화면 제목이 일곱 언어에서 같은 말이다', () => {
    expect(VIEWS.map((v) => v.label)).toEqual(['shell.nav_tasks', 'shell.view_chatting', 'shell.view_explorer'])
    expect(SIDE_EXTENSIONS).toEqual(['plugins', 'skills'])
    for (const lang of LANGS)
      for (const [screen, keys] of Object.entries(SAME)) expect(new Set(keys.map((k) => text(lang, k))).size, `${lang} ${screen}: ${keys.map((k) => text(lang, k)).join(' / ')}`).toBe(1)
  })
  it('Explorer · Extensions 는 옮기지 않고, 묶음 Extensions 와 그 안 항목은 다른 말이다', () => {
    for (const lang of LANGS) {
      expect(text(lang, 'shell.view_explorer'), lang).toBe('Explorer')
      expect(text(lang, 'shell.nav_extensions'), lang).toBe('Extensions')
      expect(text(lang, 'shell.nav_plugins'), lang).not.toBe('Extensions')
    }
  })
  it('대화 탭과 사이드바의 일반 대화는 다른 말이다', () => {
    for (const lang of LANGS) expect(text(lang, 'shell.nav_chats'), lang).not.toBe(text(lang, 'shell.view_chatting'))
  })
  it('사이드바 맨 위 오늘은 영어가 아닌 언어에서 그 언어의 말이다', () => {
    for (const lang of LANGS.filter((l) => l !== 'en')) expect(text(lang, 'shell.nav_today'), lang).not.toBe('Today')
  })
})
