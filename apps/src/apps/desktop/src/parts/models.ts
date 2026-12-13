// 모델 id → 보이는 이름 (claude-opus-5-5 → Claude Opus 5.5, agy:<id> 는 id 그대로)
import type { ModelOption } from '@tting-os/ui'

export function modelLabel(id: string | null | undefined): string {
  if (!id) return ''
  if (id.startsWith('agy:')) return id.slice(4)
  const m = /^claude-([a-z]+)-(\d+)-(\d+)$/.exec(id)
  if (m) return `Claude ${m[1]![0]!.toUpperCase()}${m[1]!.slice(1)} ${m[2]}.${m[3]}`
  return id
}

export const modelOptions = (ids: string[]): ModelOption[] => ids.map((id) => ({ id, label: modelLabel(id) }))

/** 목록에 없는 현재 값도 고를 수 있게 붙인다 */
export function withCurrent(ids: string[], current: string | null | undefined): string[] {
  return current && !ids.includes(current) ? [current, ...ids] : ids
}

/** ModelPicker 문구 (엔진 이름은 고유 명사) */
export const pickerLabels = (placeholder: string, locked = '') => ({ claude: 'Claude', agy: 'Antigravity', locked, placeholder })
