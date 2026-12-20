// 모델 id → 보이는 이름 (claude-opus-5-5 → Claude Opus 5.5, agy:gemini-4-neon-high → Gemini 4 Neon (High))
import type { ModelOption } from '@tting-task-manager/ui'
import { t } from '../i18n'

const EFFORT: Record<string, string> = { none: 'None', low: 'Low', medium: 'Medium', high: 'High', xhigh: 'XHigh', max: 'Max' }

export function modelLabel(id: string | null | undefined): string {
  if (!id) return ''
  const words = id.replace(/^agy:/, '').split('-')
  if (words.length < 2 || words.some((w) => !/^[a-z0-9.]+$/i.test(w))) return id
  const effort = EFFORT[words.at(-1)!]
  const out: string[] = []
  for (const w of effort ? words.slice(0, -1) : words) {
    const number = /^\d/.test(w)
    if (number && w.length >= 8) continue // 나온 날짜
    if (number && /^\d/.test(out.at(-1) ?? '')) out[out.length - 1] += `.${w}`
    else out.push(number ? w : w[0]!.toUpperCase() + w.slice(1))
  }
  return effort ? `${out.join(' ')} (${effort})` : out.join(' ')
}

const familyOf = (id: string) => id.replace(/-\d+/g, '')
/** `claude-opus-5` → 5000, `claude-opus-5-5` → 5005. 나온 날짜는 빼고 본다 */
function versionOf(id: string): number {
  const [major = 0, minor = 0] = (id.match(/-\d{1,3}(?!\d)/g) ?? []).map((n) => Number(n.slice(1)))
  return major * 1000 + minor
}

/** 같은 계열에 더 새 버전이 있는 Claude 모델 */
const isOlder = (id: string, ids: string[]): boolean => id.startsWith('claude-') && ids.some((x) => familyOf(x) === familyOf(id) && versionOf(x) > versionOf(id))

export const modelOptions = (ids: string[]): ModelOption[] => ids.map((id) => ({ id, label: modelLabel(id), older: isOlder(id, ids) }))

/** 목록에 없는 현재 값도 고를 수 있게 붙인다 */
export function withCurrent(ids: string[], current: string | null | undefined): string[] {
  return current && !ids.includes(current) ? [current, ...ids] : ids
}

/** ModelPicker 문구 (엔진 이름은 고유 명사) */
export const pickerLabels = (placeholder: string, locked = '') => ({ claude: 'Claude', agy: 'Antigravity', older: t('common.models_older'), locked, placeholder })
