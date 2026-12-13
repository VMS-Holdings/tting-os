// 플러그인 화면의 순수 계산 (화면 · 시험이 같이 쓴다)
import type { PluginCatalog, PluginCatalogItem, PluginFrameInfo, PluginItem } from '../../api-types'

const SCHEME_BASE = 'tting-os-plugin://'
const WINDOWS_BASE = 'http://tting-os-plugin.localhost/'
/** 정적 UI 주소. Windows WebView2 는 커스텀 프로토콜을 http 의 localhost 하위 이름으로만 연다 (b02 §6-1) */
export function frameSrc(f: Pick<PluginFrameInfo, 'id' | 'entry' | 'version'>, platform: string | undefined): string {
  const path = `${encodeURIComponent(f.entry)}?v=${encodeURIComponent(f.version)}`
  const base = platform?.startsWith('windows') ? WINDOWS_BASE : SCHEME_BASE
  return `${base}${f.id}/${path}`
}

/** 카탈로그와 설치본을 한 줄로 합친 칸 */
export interface Entry {
  id: string
  name: string
  description: string
  category: string
  catalog?: PluginCatalogItem
  installed?: PluginItem
}

export function mergeEntries(list: PluginItem[], catalog: PluginCatalog | undefined): Entry[] {
  const out = new Map<string, Entry>()
  for (const c of catalog?.items ?? []) {
    out.set(c.id, { id: c.id, name: c.name, description: c.description, category: c.category, catalog: c })
  }
  for (const p of list) {
    const prev = out.get(p.id)
    out.set(p.id, {
      id: p.id,
      name: p.name || prev?.name || p.id,
      description: p.description ?? prev?.description ?? '',
      category: p.builtin ? 'builtin' : (p.category ?? prev?.category ?? 'other'),
      catalog: prev?.catalog,
      installed: p,
    })
  }
  return [...out.values()]
}

