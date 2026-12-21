// 모델을 고르는 자리는 모두 이것을 쓴다: 선택 상자 둘 (모델 · 노력).
import { cn, Field, ModelPicker, Select } from '@tting-task-manager/ui'
import type { Effort } from '../api-types'
import { useT } from '../i18n'
import { effortLabel, isAgy, joinModel, modelChoices, type ModelCatalog, type ModelEffort, modelOptions, pickerLabels, splitModel, switchModel } from './models'

const DEFAULT = 'default'

export function ModelEffortPicker({
  value,
  onChange,
  catalog,
  standing = '',
  follow,
  pins,
  turns,
  size = 'sm',
  layout = 'row',
  taken = [],
  disabled,
  className,
  effortClassName,
  'aria-label': label,
}: {
  value: ModelEffort
  onChange: (v: ModelEffort) => void
  catalog: ModelCatalog | undefined
  /** 노력을 고르지 않았을 때 쓰이는 노력 (영역 · 역할 설정). 「기본」 옆에 보인다 */
  standing?: Effort
  follow?: { label: string; model: string }
  /** 노력만 따로 저장할 칸이 없다: 노력을 고르면 따르던 모델도 함께 정한다 */
  pins?: boolean
  turns?: number
  size?: 'sm' | 'md'
  /** `fields` 는 상자마다 이름을 붙여 그리드 두 칸에, `stack` 은 위아래로 */
  layout?: 'row' | 'stack' | 'fields'
  taken?: readonly string[]
  disabled?: boolean
  className?: string
  effortClassName?: string
  'aria-label'?: string
}) {
  const t = useT()
  const followed = splitModel(follow?.model)
  const following = !value.model && !!follow
  const at: ModelEffort = value.model ? value : { model: followed.model, effort: value.effort }
  const choices = modelChoices(catalog, at)
  const isTaken = (m: string, e: Effort) => taken.includes(joinModel({ model: m, effort: e }))
  const wide = layout !== 'row'
  const efforts = choices.find((c) => c.model === at.model)?.efforts ?? ['']
  const fixed = following && isAgy(followed.model)
  const base = (following && followed.effort) || standing
  const name = (e: Effort) => (!e && base && efforts.includes(base) ? t('work.effort_default_of', { effort: effortLabel(base) }) : effortLabel(e))

  const toFollow = (): ModelEffort => ({ model: '', effort: pins || isAgy(followed.model) ? '' : switchModel(choices, followed.model, at.effort).effort })

  const model = (
    <ModelPicker
      size={size}
      className={cn(wide ? 'min-w-0' : 'w-auto min-w-14', className)}
      value={following ? DEFAULT : value.model || undefined}
      onChange={(m) => onChange(m === DEFAULT ? toFollow() : switchModel(choices, m, at.effort, taken))}
      models={modelOptions(choices.filter((c) => c.model === at.model || c.efforts.some((e) => !isTaken(c.model, e))))}
      special={follow ? [{ id: DEFAULT, label: follow.label }] : undefined}
      turns={turns}
      labels={pickerLabels(t('common.model'), t('chat.engine_locked'))}
      aria-label={label ?? t('common.model')}
      disabled={disabled}
    />
  )
  const effort = (
    <Select
      size={size}
      className={cn(wide ? 'min-w-0' : 'w-auto min-w-14', effortClassName)}
      value={(fixed && !value.effort ? followed.effort : value.effort) || DEFAULT}
      onValueChange={(v) => onChange({ model: following && pins ? followed.model : value.model, effort: efforts.find((e) => e === v) ?? '' })}
      options={efforts.map((e) => ({ value: e || DEFAULT, label: name(e), disabled: isTaken(at.model, e) }))}
      aria-label={label ? `${label} · ${t('work.effort')}` : t('work.effort')}
      disabled={disabled || efforts.length < 2 || (fixed && !pins)}
    />
  )
  if (layout !== 'fields')
    return (
      <div className={cn('flex min-w-0', wide ? 'flex-1 flex-col gap-1' : 'items-center gap-1.5')} data-model-effort>
        {model}
        {effort}
      </div>
    )
  return (
    <>
      <Field label={t('common.model')}>{model}</Field>
      <Field label={t('work.effort')}>{effort}</Field>
    </>
  )
}
