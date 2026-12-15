// 코딩 에이전트 제공자: 보이는 이름(고유 명사) · 사용량이 있는 제공자
import type { Provider } from '../api-types'

const NAMES: Record<string, string> = { claude: 'Claude Code', agy: 'Antigravity', codex: 'ChatGPT · Codex', grok: 'Grok' }

export const providerName = (id: string): string => NAMES[id] ?? id

export type UsedProvider = Provider & { usage: NonNullable<Provider['usage']> }

/** 사용량 자료가 있는 제공자만 (설치 안 됨 · 못 읽음 · 빈 목록은 뺀다) */
export const withUsage = (providers: Provider[] | undefined): UsedProvider[] =>
  (providers ?? []).filter((p): p is UsedProvider => p.installed !== false && !!p.usage?.length)
