import { describe, expect, it } from 'vitest'
import { fromFiles, LANGS } from '@tting-os/i18n'
import { MENU_IDS } from '../settings/menus'
import { JUMPS, matchJumps } from './jumps'

const messages = fromFiles(import.meta.glob<Record<string, string>>('../../../../../../locales/*/*.json', { eager: true, import: 'default' }))
const allNames = (key: string) => LANGS.map((l) => messages[l]![key]!)
const find = (q: string) => matchJumps(JUMPS, q, allNames).map((j) => j.id)

describe('⌘K 바로 가기', () => {
  it('모든 화면과 설정 메뉴가 있다', () => {
    const ids = JUMPS.map((j) => j.id)
    for (const id of ['today', 'chatting', 'chats', 'note', 'tasks', 'mail', 'people', 'graph', 'trigger', 'market', 'plugins', 'skills', 'docs', 'help', 'settings']) expect(ids).toContain(id)
    expect(ids.filter((i) => i.startsWith('settings:'))).toEqual(MENU_IDS.map((m) => `settings:${m}`))
  })
  it('오늘과 탭 셋에는 숫자 키가 적힌다', () => {
    expect(['today', 'tasks', 'chatting', 'explorer'].map((id) => JUMPS.find((j) => j.id === id)?.key)).toEqual(['1', '2', '3', '4'])
    expect(JUMPS.find((j) => j.id === 'today')?.route).toEqual({ screen: 'today' })
    for (const q of ['today', '오늘']) expect(find(q)[0]).toBe('today')
  })
  it('영어 · 한국어 이름으로 찾는다', () => {
    for (const q of ['mail', '메일']) expect(find(q)).toContain('mail')
    for (const q of ['Marketplace', '마켓']) expect(find(q)).toContain('market')
    for (const q of ['plugin', '플러그인', 'extensions']) expect(find(q)).toContain('plugins')
    for (const q of ['skills', '스킬', 'extensions']) expect(find(q)).toContain('skills')
    for (const q of ['models', '모델', 'settings model', '설정 모델']) expect(find(q)).toContain('settings:models')
    for (const q of ['connections', '연결']) expect(find(q)).toContain('settings:connections')
    for (const q of ['설정', 'settings']) expect(find(q)[0]).toBe('settings')
    for (const q of ['chats', '대화', 'chatting']) expect(find(q)).toContain('chatting')
    for (const q of ['chats', '일반 대화', '通常の会話']) expect(find(q)).toContain('chats')
    expect(JUMPS.find((j) => j.id === 'chats')?.route).toEqual({ screen: 'chats' })
    for (const q of ['task', '할 일', 'board', '보드', 'list']) expect(find(q)).toContain('tasks')
    for (const q of ['docs', '문서']) expect(find(q)).toContain('docs')
    for (const q of ['explorer', '보관함', '폴더', 'folder']) expect(find(q)).toContain('explorer')
  })
  it('설정에서 뺀 메뉴는 옮겨 간 화면이 나온다', () => {
    const ids = JUMPS.map((j) => j.id)
    for (const gone of ['settings:plugins', 'settings:marketplace', 'settings:batch']) expect(ids).not.toContain(gone)
    for (const q of ['batch', '배치', '예약', 'scheduler']) expect(find(q)).toContain('schedules')
    expect(JUMPS.find((j) => j.id === 'schedules')?.route).toEqual({ screen: 'trigger', tab: 'scheduler' })
  })
  it('새 메뉴 이름으로 찾는다', () => {
    for (const q of ['api', 'API 키', 'keys']) expect(find(q)).toContain('settings:agents')
    for (const q of ['command', '명령줄']) expect(find(q)).toContain('settings:tools')
  })
  it('사이드바의 일반 대화는 설정 → 역할 · 영역의 「일반 대화」와 일곱 언어 모두 같은 낱말이다', () => {
    expect(allNames('shell.nav_chats')).toEqual(allNames('work.area_chat'))
  })
  it('이름이 아닌 말에는 나오지 않는다', () => {
    expect(find('billing')).toEqual([])
    expect(find('ail')).toEqual([])
  })
})
