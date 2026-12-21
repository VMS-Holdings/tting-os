// apps/docs/<slug>/index.<lang>.md 를 번들에 넣는다 (오프라인에서도 보인다)
import type { FigureMark } from '@tting-task-manager/ui'
import { getLang } from '../../i18n'
import { keyText } from '../../shell/hotkey'

const RAW = import.meta.glob('../../../../../../docs/*/index*.md', { query: '?raw', import: 'default', eager: true }) as Record<string, string>
const SHOT_JSON = import.meta.glob('../../../../../../docs/*/shots/*.json', { import: 'default', eager: true }) as Record<
  string,
  { width: number; height: number; marks: FigureMark[] }
>
const SHOT_PNG = import.meta.glob('../../../../../../docs/*/shots/*.png', { query: '?url', import: 'default', eager: true }) as Record<string, string>

interface Guide {
  slug: string
  title: string
  summary: string
  group: string
  order: number
  body: string
}

/** 머리말(--- key: value ---) 과 본문 나누기 */
function parseFrontmatter(raw: string): { meta: Record<string, string>; body: string } {
  const m = /^---\r?\n([\s\S]*?)\r?\n---\r?\n?/.exec(raw)
  if (!m) return { meta: {}, body: raw }
  const meta: Record<string, string> = {}
  for (const line of m[1]!.split(/\r?\n/)) {
    const i = line.indexOf(':')
    if (i > 0) meta[line.slice(0, i).trim()] = line.slice(i + 1).trim().replace(/^["']|["']$/g, '')
  }
  return { meta, body: raw.slice(m[0].length) }
}

// 무리 순서 (6개). 머리말 group 은 이 id 중 하나
const GROUP_ORDER = ['start', 'work', 'runs', 'knowledge', 'auto', 'settings'] as const
export const isGroup = (g: string): g is (typeof GROUP_ORDER)[number] => (GROUP_ORDER as readonly string[]).includes(g)

/** 앱 언어 → en → index.md 순으로 고른 가이드 목록 */
export function guides(): Guide[] {
  const lang = getLang()
  const bySlug = new Map<string, Map<string, string>>()
  for (const [path, raw] of Object.entries(RAW)) {
    const [slug, file] = path.split('/').slice(-2) as [string, string]
    const l = /^index\.(.+)\.md$/.exec(file)?.[1] ?? ''
    if (!bySlug.has(slug)) bySlug.set(slug, new Map())
    bySlug.get(slug)!.set(l, raw)
  }
  return [...bySlug.entries()]
    .map(([slug, langs]) => {
      const raw = langs.get(lang) ?? langs.get('en') ?? langs.get('') ?? ''
      const { meta, body } = parseFrontmatter(raw)
      return {
        slug,
        title: meta.title ?? slug,
        summary: meta.summary ?? '',
        group: meta.group ?? '',
        order: Number(meta.order ?? 99),
        body: keyText(body),
      }
    })
    .sort((a, b) => {
      const g = (x: string) => ((GROUP_ORDER as readonly string[]).indexOf(x) < 0 ? 99 : (GROUP_ORDER as readonly string[]).indexOf(x))
      return g(a.group) - g(b.group) || a.order - b.order
    })
}

/** 가이드 안의 그림 (`shots/<name>.png`) 주소와 마크 */
export function shotOf(slug: string, src: string): { url: string; marks?: { width: number; height: number; marks: FigureMark[] } } | null {
  const rel = src.replace(/^\.\//, '')
  const key = Object.keys(SHOT_PNG).find((k) => k.endsWith(`/docs/${slug}/${rel}`))
  if (!key) return null
  const jsonKey = key.replace(/\.png$/, '.json')
  return { url: SHOT_PNG[key]!, marks: SHOT_JSON[jsonKey] }
}

/** `../<slug>/index.md` 링크 → slug */
export function linkSlug(href: string): string | null {
  const m = /^(?:\.\.\/)?([a-z0-9-]+)\/index\.md(?:#.*)?$/.exec(href)
  return m ? m[1]! : null
}
