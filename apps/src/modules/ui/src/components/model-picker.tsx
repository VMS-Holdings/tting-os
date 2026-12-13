// 모델 고르기. Claude 는 순수 id, Antigravity 는 `agy:<id>`. 대화가 한 턴이라도 지났으면 다른 엔진 모델은 막는다.
import { Select, type SelectGroup } from './form'

type Engine = 'claude' | 'agy'

const engineOfModel = (id: string): Engine => (id.startsWith('agy:') ? 'agy' : 'claude')
const engineModelId = (id: string): string => (id.startsWith('agy:') ? id.slice(4) : id)

export interface ModelOption {
  id: string
  label?: string
}

export function ModelPicker({
  value,
  onChange,
  models,
  turns = 0,
  size = 'sm',
  className,
  labels = { claude: 'Claude', agy: 'Antigravity', locked: 'Other engines start in a new chat', placeholder: 'Model' },
  'aria-label': ariaLabel = 'Model',
  special,
  disabled,
}: {
  /** 엔진 묶음 위에 따로 보이는 특수 값 (예: 플러그인 설정의 'off') */
  special?: ModelOption[]
  disabled?: boolean
  value?: string
  onChange: (id: string) => void
  models: ModelOption[]
  turns?: number
  size?: 'sm' | 'md'
  className?: string
  labels?: { claude: string; agy: string; locked: string; placeholder: string }
  'aria-label'?: string
}) {
  const current = value ? engineOfModel(value) : null
  const locked = turns > 0 && current !== null && !(value && special?.some((m) => m.id === value))
  const specialIds = new Set((special ?? []).map((m) => m.id))
  const engineGroups: SelectGroup[] = (['claude', 'agy'] as const)
    .map((engine) => ({
      label: engine === 'claude' ? labels.claude : labels.agy,
      options: models
        .filter((m) => engineOfModel(m.id) === engine && !specialIds.has(m.id))
        .map((m) => {
          const off = locked && engine !== current
          return {
            value: m.id,
            label: m.label ?? engineModelId(m.id),
            disabled: off,
            hint: off ? labels.locked : undefined,
          }
        }),
    }))
    .filter((g) => g.options.length > 0)
  const groups: SelectGroup[] = special?.length ? [{ options: special.map((m) => ({ value: m.id, label: m.label ?? m.id })) }, ...engineGroups] : engineGroups
  return (
    <Select
      aria-label={ariaLabel}
      value={value}
      onValueChange={onChange}
      groups={groups}
      size={size}
      disabled={disabled}
      placeholder={labels.placeholder}
      className={className ?? 'w-auto min-w-[168px]'}
    />
  )
}
