// AI 비서: 비서가 연 대화도 일반 대화다. 고정 자료의 대화에 그대로 얹는다. 캐릭터 만들기는 잠깐 뒤에 다섯 모습을 그린 것으로 친다.
import { emitLocal } from '../api'
import type { AssistantLibrary, AssistantMoodId } from '../api-types'
import chat from './chat'
import { FixtureError, type Handlers } from './types'

const MOODS: AssistantMoodId[] = ['idle', 'called', 'listen', 'think', 'speak']
const MADE = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><circle cx="48" cy="50" r="36" fill="steelblue"/><circle cx="36" cy="46" r="5" fill="white"/><circle cx="60" cy="46" r="5" fill="white"/></svg>`
const MAKE_MS = 500

const LIB: AssistantLibrary = { sources: [], character: null, making: false, error: null }
const BYTES = new Map<string, { file: string; poster: string }>()
const changed = () => setTimeout(() => emitLocal({ kind: 'changed', data: { scope: 'assistant' } }), 0)
const source = (id: string) => {
  const s = LIB.sources.find((x) => x.id === id)
  if (!s) throw new FixtureError('not_found', `assistant file ${id}`)
  return s
}

export default {
  'assistant.send': ({ session, text }) => {
    const id = session ?? chat['chat.create']({}).id
    chat['chat.send']({ session: id, text, files: [] })
    return { session: id }
  },
  'assistant.screen': () => ({ ok: true }),
  'assistant.get': () => LIB,
  'assistant.source_put': ({ id, name, mime, data, poster }) => {
    const s = id ? source(id) : { id: `F${LIB.sources.length + 1}-${Date.now()}`, name: name ?? 'file', mime: mime ?? 'application/octet-stream', size: 0, poster: 0 }
    if (!id) LIB.sources.push(s)
    const kept = BYTES.get(s.id) ?? { file: '', poster: '' }
    const bytes = atob(data)
    if (poster) (kept.poster += bytes), (s.poster += bytes.length)
    else (kept.file += bytes), (s.size += bytes.length)
    BYTES.set(s.id, kept)
    changed()
    return s
  },
  'assistant.source_delete': ({ id }) => {
    source(id)
    LIB.sources = LIB.sources.filter((s) => s.id !== id)
    changed()
    return { ok: true }
  },
  'assistant.media_read': ({ source: id, poster, mood }) => {
    if (id) {
      const s = source(id)
      const kept = BYTES.get(id)
      const bytes = (poster ? kept?.poster : kept?.file) ?? ''
      return { data: btoa(bytes), size: bytes.length, mime: poster ? 'image/png' : s.mime }
    }
    if (!mood || !LIB.character?.moods[mood]) throw new FixtureError('not_found', `assistant file ${mood}`)
    return { data: btoa(MADE), size: MADE.length, mime: 'image/svg+xml' }
  },
  'assistant.make_character': () => {
    LIB.making = true
    changed()
    setTimeout(() => {
      LIB.character = { made_at: new Date().toISOString(), moods: Object.fromEntries(MOODS.map((m) => [m, { kind: 'svg' }])) }
      LIB.making = false
      changed()
    }, MAKE_MS)
    return { ok: true }
  },
} satisfies Handlers
