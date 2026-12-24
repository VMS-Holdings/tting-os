// 코딩 에이전트 제공자: 보이는 이름(고유 명사) · 사용량이 있는 제공자 · 사용량 이름
import type { Provider } from '../api-types'
import { t } from '../i18n'

const NAMES: Record<string, string> = { claude: 'Claude Code', agy: 'Antigravity', antigravity: 'Antigravity', codex: 'ChatGPT · Codex', grok: 'Grok' }

/** CLI 를 깐 도구의 이름(고유 명사). 공식 설치 스크립트는 화면 문구로 적는다 */
export const INSTALLERS = { homebrew: 'Homebrew', npm: 'npm', pnpm: 'pnpm', bun: 'Bun', mise: 'mise', winget: 'WinGet', apt: 'apt', dnf: 'dnf', apk: 'apk' } as const

export const providerName = (id: string): string => NAMES[id] ?? id

export type UsedProvider = Provider & { usage: NonNullable<Provider['usage']> }

/** 사용량 자료가 있는 제공자만 (설치 안 됨 · 못 읽음 · 빈 목록은 뺀다) */
export const withUsage = (providers: Provider[] | undefined): UsedProvider[] =>
  (providers ?? []).filter((p): p is UsedProvider => p.installed !== false && !!p.usage?.length)

export const USAGE_STALE_MS = 120_000

/** 읽은 지 2분이 넘었는가 (읽은 시각을 모르면 오래된 것으로 본다) */
export const usageStale = (at: string | null | undefined, now = Date.now()): boolean => !at || now - new Date(at).getTime() > USAGE_STALE_MS

const LIMIT_SPANS = { day: 'settings.usage_name.days', hour: 'settings.usage_name.hours', minute: 'settings.usage_name.minutes' } as const

/** 서버가 준 사용량 이름(영어)을 화면 언어로. 아는 이름만 옮기고 모르는 이름은 그대로 보인다 */
export function usageLabel(label: string): string {
  if (label === 'Current session') return t('settings.usage_name.session')
  if (label === 'Weekly limit') return t('settings.usage_name.weekly')
  const week = /^Current week \((.+?)( only)?\)$/.exec(label)
  if (week) return week[1] === 'all models' ? t('settings.usage_name.week_all') : t('settings.usage_name.week_model', { model: week[1]! })
  const span = /^(\d+)-(day|hour|minute) limit$/.exec(label)
  if (span) return t(LIMIT_SPANS[span[2] as keyof typeof LIMIT_SPANS], { n: Number(span[1]) })
  return label
}
