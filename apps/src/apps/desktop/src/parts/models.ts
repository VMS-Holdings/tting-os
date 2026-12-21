// 모델 값 하나에 모델과 노력이 함께 들어 있다: `claude-opus-5-5-high`, `agy:gemini-4-neon-high`. 화면은 둘로 나눠 고르고 합쳐서 보낸다.
import type { ModelOption } from '@tting-task-manager/ui'
import type { AgentsOverview, Effort } from '../api-types'
import { t } from '../i18n'

const LEVELS = ['none', 'low', 'medium', 'high', 'xhigh', 'max'] as const satisfies readonly Effort[]
const CLAUDE_LEVELS = LEVELS.slice(1)
const isLevel = (s: string): s is (typeof LEVELS)[number] => LEVELS.some((l) => l === s)
export const isAgy = (id: string): boolean => id.startsWith('agy:')

/** `effort` 가 '' 이면 기본 노력, `model` 이 '' 이면 따르는 모델 */
export interface ModelEffort {
  model: string
  effort: Effort
}
export type ModelCatalog = Pick<AgentsOverview, 'chat_models' | 'model_efforts'>

export function splitModel(id: string | null | undefined): ModelEffort {
  const [, model, tail] = /^(.+)-([a-z]+)$/.exec(id ?? '') ?? []
  return model && tail && isLevel(tail) ? { model, effort: tail } : { model: id ?? '', effort: '' }
}
export const joinModel = ({ model, effort }: ModelEffort): string => (model && effort ? `${model}-${effort}` : model)

/** 노력을 따로 적는 설정(영역 · 역할 · 반복 작업)과 주고받는 모양. Antigravity 의 노력은 모델 id 에 남는다 */
export const fromFields = (model: string, effort: Effort): ModelEffort => {
  const own = splitModel(model)
  return { model: own.model, effort: own.effort || (isAgy(model) ? '' : effort) }
}
export const toFields = (v: ModelEffort): ModelEffort => (isAgy(v.model) ? { model: joinModel(v), effort: '' } : v)

export const effortLabel = (e: Effort): string => (e ? t(`work.effort_${e}`) : t('work.effort_default'))

/** claude-opus-5-5 → Claude Opus 5.5, agy:gemini-4-neon-high → Gemini 4 Neon (높음) */
export function modelLabel(id: string | null | undefined): string {
  if (!id) return ''
  const { model, effort } = splitModel(id)
  const words = model.replace(/^agy:/, '').split('-')
  if (words.length < 2 || words.some((w) => !/^[a-z0-9.]+$/i.test(w))) return id
  const out: string[] = []
  for (const w of words) {
    const number = /^\d/.test(w)
    if (number && w.length >= 8) continue // 나온 날짜
    if (number && /^\d/.test(out.at(-1) ?? '')) out[out.length - 1] += `.${w}`
    else out.push(number ? w : w[0]!.toUpperCase() + w.slice(1))
  }
  // Claude 모델은 두 CLI 에 다 있다
  if (model.startsWith('agy:claude-')) out.push('· Antigravity')
  return effort ? `${out.join(' ')} (${effortLabel(effort)})` : out.join(' ')
}

export interface ModelChoice {
  model: string
  /** 고를 수 있는 노력, 낮은 것부터. '' 는 기본 노력 */
  efforts: Effort[]
  first: Effort
}

const byLevel = (a: Effort, b: Effort): number => (a ? LEVELS.indexOf(a) : -1) - (b ? LEVELS.indexOf(b) : -1)

/** 고르는 목록: 모델마다 하나. 목록에 없는 현재 값도 고를 수 있게 붙인다 */
export function modelChoices(catalog: ModelCatalog | undefined, current?: ModelEffort): ModelChoice[] {
  const out = new Map<string, ModelChoice>()
  const add = (id: string, at: ModelEffort) => {
    const seen = out.get(at.model)
    if (seen) seen.efforts = [...new Set([...seen.efforts, at.effort])].sort(byLevel)
    else if (isAgy(id)) out.set(at.model, { model: at.model, efforts: [at.effort], first: at.effort })
    else out.set(at.model, { model: at.model, efforts: ['', ...(catalog?.model_efforts[at.model] ?? CLAUDE_LEVELS)], first: '' })
  }
  for (const id of catalog?.chat_models ?? []) add(id, splitModel(id))
  if (!current?.model) return [...out.values()]
  const listed = out.has(current.model)
  add(current.model, current)
  const all = [...out.values()]
  return listed ? all : [all.pop()!, ...all]
}

/** 모델을 바꾼다. 쓰던 노력이 새 모델에도 있으면 그대로 두고, `taken` 에 있는 조합은 피한다 */
export function switchModel(choices: ModelChoice[], model: string, effort: Effort, taken: readonly string[] = []): ModelEffort {
  const { efforts, first } = choices.find((c) => c.model === model) ?? { efforts: [effort], first: effort }
  const order = [...(efforts.includes(effort) ? [effort] : []), first, ...efforts]
  return { model, effort: order.find((e) => !taken.includes(joinModel({ model, effort: e }))) ?? first }
}

const familyOf = (id: string) => id.replace(/-\d+/g, '')
/** `claude-opus-5` → 5000, `claude-opus-5-5` → 5005. 나온 날짜는 빼고 본다 */
function versionOf(id: string): number {
  const [major = 0, minor = 0] = (id.match(/-\d{1,3}(?!\d)/g) ?? []).map((n) => Number(n.slice(1)))
  return major * 1000 + minor
}

/** 같은 계열에 더 새 버전이 있는 Claude 모델 */
const isOlder = (id: string, ids: string[]): boolean => id.startsWith('claude-') && ids.some((x) => familyOf(x) === familyOf(id) && versionOf(x) > versionOf(id))

export const modelOptions = (choices: ModelChoice[]): ModelOption[] => {
  const ids = choices.map((c) => c.model)
  return ids.map((id) => ({ id, label: modelLabel(id), older: isOlder(id, ids) }))
}

/** ModelPicker 문구 (엔진 이름은 고유 명사) */
export const pickerLabels = (placeholder: string, locked = '') => ({ claude: 'Claude', agy: 'Antigravity', older: t('common.models_older'), locked, placeholder })
