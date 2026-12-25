// 설정 → 대화 · Run: 영역(일반 대화 · 할 일 대화방 · Run)마다 기본 모델 · 노력 · 승인/막을 도구 · 지침. 역할은 스킬 화면에 있다
import { Button, ErrorLine, FilterChip, SkeletonList, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import type { WorkArea, WorkDesign } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { ModelEffortPicker } from '../../parts/ModelEffortPicker'
import { fromFields, type ModelEffort, toFields } from '../../parts/models'
import { act, useLatest } from '../../shell/data'
import { SkillEditor } from './SkillEditor'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'

const AREAS: WorkArea[] = ['chat', 'task_chat', 'run']

const SKILL_NAMES: Record<string, MsgKey> = {
  'app-sessions/app-mcp-instructions': 'work.skill_app_mcp',
  'app-sessions/task-chat-room-rules': 'work.skill_task_room',
  'delegated-runs/run-rules': 'work.skill_run_rules',
  'delegated-runs/run-start-message': 'work.skill_run_start',
  'app-sessions/visualization-html': 'work.skill_pages',
}

/** mcp__tting-task-manager__queue_output → tting-task-manager:queue_output · mcp__tting-task-manager(서버 전체) → tting-task-manager:* */
const toolLabel = (name: string) => (name.startsWith('mcp__') && !name.slice(5).includes('__') ? `${name.slice(5)}:*` : name.replace(/^mcp__(.+?)__/, '$1:'))

export function WorkPage() {
  const t = useT()
  const head = { title: t('settings.menu.work'), description: t('settings.menu_desc.work') }
  const q = useLatest('agents.work', {}, { scopes: ['settings', 'agents', 'skills'] })
  const [skill, setSkill] = React.useState<string | null>(null)
  if (q.error && !q.data)
    return (
      <SettingsPage {...head}>
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      </SettingsPage>
    )
  if (!q.data)
    return (
      <SettingsPage {...head}>
        <SkeletonList />
      </SettingsPage>
    )
  const d = q.data
  const apply = (next: WorkDesign | undefined, msg: string) => {
    if (!next) return
    q.set(next)
    toast(msg, { level: 'ok' })
  }
  return (
    <SettingsPage {...head}>
      {AREAS.map((a) => (
        <AreaSection key={a} area={a} d={d} onSaved={(next) => apply(next, t('work.area_saved', { area: t(`work.area_${a}`) }))} onEditSkill={setSkill} />
      ))}
      {skill ? <SkillEditor id={skill} onClose={() => setSkill(null)} /> : null}
    </SettingsPage>
  )
}

function AreaSection({ area, d, onSaved, onEditSkill }: { area: WorkArea; d: WorkDesign; onSaved: (next: WorkDesign | undefined) => void; onEditSkill: (id: string) => void }) {
  const t = useT()
  const s = d.areas[area]
  const set = async (p: Partial<ModelEffort> & { ask?: string[]; deny?: string[] }) => onSaved(await act('agents.set_area', { area, ...p }))
  const toggle = (list: 'ask' | 'deny', tool: string) => {
    const cur = s[list]
    void set({ [list]: cur.includes(tool) ? cur.filter((x) => x !== tool) : [...cur, tool] })
  }
  const follows = area === 'task_chat' && !!s.follows
  return (
    <SettingsSection title={t(`work.area_${area}`)} description={t(`work.area_desc_${area}`)}>
      <SettingsRow data-area={area} label={t('work.model')} hint={t(`work.model_hint_${area}`)}>
        <ModelEffortPicker
          className="w-48"
          effortClassName="w-36"
          value={fromFields(follows ? '' : s.model, s.effort)}
          onChange={(v) => void set(toFields(v))}
          catalog={d}
          follow={area === 'task_chat' ? { label: t('work.follows'), model: s.model } : undefined}
        />
      </SettingsRow>
      {(['ask', 'deny'] as const).map((list) => (
        <SettingsRow
          key={list}
          label={t(`work.${list}`)}
          hint={t(`work.${list}_hint`)}
          below={
            d.tools.length ? (
              <div className="flex flex-wrap gap-1.5" role="group" aria-label={t(`work.${list}`)}>
                {d.tools.map((tool) => (
                  <FilterChip
                    key={tool}
                    active={s[list].includes(tool)}
                    title={tool}
                    className={list === 'deny' && s.deny.includes(tool) ? 'border-danger bg-danger-soft font-mono' : 'font-mono'}
                    onClick={() => toggle(list, tool)}
                  >
                    {toolLabel(tool)}
                  </FilterChip>
                ))}
              </div>
            ) : (
              <p className="text-meta text-ink2">{t('work.no_tools')}</p>
            )
          }
        />
      ))}
      <SettingsRow
        label={t('work.instructions')}
        hint={t('work.instructions_hint')}
        below={
          <div className="flex flex-col divide-y divide-line rounded-lg border border-line">
            {s.skills.map((id) => (
              <div key={id} className="flex items-center gap-3 px-3 py-2">
                <div className="min-w-0 flex-1">
                  <div className="truncate text-sub text-ink">{SKILL_NAMES[id] ? t(SKILL_NAMES[id]) : id}</div>
                  <div className="truncate font-mono text-meta text-ink2">{id}</div>
                </div>
                <Button size="sm" onClick={() => onEditSkill(id)}>
                  {t('work.edit')}
                </Button>
              </div>
            ))}
          </div>
        }
      />
    </SettingsSection>
  )
}
