// 설정 → 작업 설계: 영역(일반 대화 · 할 일 대화방 · Run)마다 기본 모델 · 추론 강도 · 승인/막을 도구 · 지침, 그리고 Run 역할
import {
  AlertDialog,
  Badge,
  Button,
  Dialog,
  DialogContent,
  ErrorLine,
  Field,
  FilterChip,
  IconButton,
  Input,
  ModelPicker,
  Select,
  SkeletonList,
  Textarea,
  toast,
} from '@tting-task-manager/ui'
import { Plus, Trash2 } from 'lucide-react'
import * as React from 'react'
import type { Effort, RoleSetting, WorkArea, WorkDesign } from '../../api-types'
import { type MsgKey, t, useT } from '../../i18n'
import { modelLabel, modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { BUILTIN_ROLES, roleLabel } from '../../parts/roles'
import { act, useLatest } from '../../shell/data'
import { SkillEditor } from './SkillEditor'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'

const ROLE_EXAMPLE = 'reviewer'

const AREAS: WorkArea[] = ['chat', 'task_chat', 'run']
/** Radix Select 은 빈 값을 못 가져서 '' 대신 쓰는 표식 */
const DEFAULT = '__default'
const ROLE_NAME = /^[a-z][a-z0-9-]{1,30}$/

const SKILL_NAMES: Record<string, MsgKey> = {
  'app-sessions/app-mcp-instructions': 'work.skill_app_mcp',
  'app-sessions/task-chat-room-rules': 'work.skill_task_room',
  'delegated-runs/run-rules': 'work.skill_run_rules',
  'delegated-runs/run-start-message': 'work.skill_run_start',
}

const effortLabel = (e: Effort) => (e ? t(`work.effort_${e}`) : t('work.effort_default'))
const effortOptions = (efforts: WorkDesign['efforts']) => [{ value: DEFAULT, label: t('work.effort_default') }, ...efforts.map((e) => ({ value: e, label: effortLabel(e) }))]
const toEffort = (v: string, efforts: WorkDesign['efforts']): Effort => efforts.find((e) => e === v) ?? ''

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
      <RolesSection d={d} onSaved={apply} onEditSkill={setSkill} />
      {skill ? <SkillEditor id={skill} onClose={() => setSkill(null)} /> : null}
    </SettingsPage>
  )
}

function AreaSection({ area, d, onSaved, onEditSkill }: { area: WorkArea; d: WorkDesign; onSaved: (next: WorkDesign | undefined) => void; onEditSkill: (id: string) => void }) {
  const t = useT()
  const s = d.areas[area]
  const set = async (p: { model?: string; effort?: Effort; ask?: string[]; deny?: string[] }) => onSaved(await act('agents.set_area', { area, ...p }))
  const toggle = (list: 'ask' | 'deny', tool: string) => {
    const cur = s[list]
    void set({ [list]: cur.includes(tool) ? cur.filter((x) => x !== tool) : [...cur, tool] })
  }
  const follows = area === 'task_chat' && !!s.follows
  return (
    <SettingsSection title={t(`work.area_${area}`)} description={t(`work.area_desc_${area}`)}>
      <SettingsRow data-area={area} label={t('work.model')} hint={t(`work.model_hint_${area}`)}>
        <ModelPicker
          className="w-60"
          value={follows ? DEFAULT : s.model}
          onChange={(m) => void set({ model: m === DEFAULT ? '' : m })}
          models={modelOptions(withCurrent(d.chat_models, follows ? null : s.model))}
          special={area === 'task_chat' ? [{ id: DEFAULT, label: t('work.follows') }] : undefined}
          labels={pickerLabels(t('common.model'))}
          aria-label={t('work.model')}
        />
      </SettingsRow>
      <SettingsRow label={t('work.effort')} hint={t('work.effort_hint')}>
        <Select
          className="w-40"
          aria-label={t('work.effort')}
          value={s.effort || DEFAULT}
          onValueChange={(v) => void set({ effort: toEffort(v, d.efforts) })}
          options={effortOptions(d.efforts)}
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

function RolesSection({ d, onSaved, onEditSkill }: { d: WorkDesign; onSaved: (next: WorkDesign | undefined, msg: string) => void; onEditSkill: (id: string) => void }) {
  const t = useT()
  const [editing, setEditing] = React.useState<RoleSetting | 'new' | null>(null)
  const [deleting, setDeleting] = React.useState<RoleSetting | null>(null)
  return (
    <SettingsSection
      title={t('work.roles')}
      description={t('work.roles_hint')}
      actions={
        <Button size="sm" onClick={() => setEditing('new')}>
          <Plus />
          {t('work.role_add')}
        </Button>
      }
    >
      {d.roles.map((r) => (
        <SettingsRow
          key={r.name}
          data-area="roles"
          label={
            <span className="flex items-center gap-2">
              <span className="font-medium">{roleLabel(r.name, d.roles)}</span>
              <Badge tone={r.builtin ? 'outline' : 'accent'}>{r.builtin ? t('work.role_builtin') : t('work.role_custom')}</Badge>
            </span>
          }
          hint={[r.name, r.model ? modelLabel(r.model) : t('work.role_model_default'), `${t('work.effort')} ${effortLabel(r.effort)}`].join(' · ')}
        >
          <Button size="sm" onClick={() => onEditSkill(r.skill)}>
            {t('work.instructions')}
          </Button>
          <Button size="sm" onClick={() => setEditing(r)}>
            {t('work.edit')}
          </Button>
          {r.builtin ? null : (
            <IconButton size="sm" label={t('work.role_delete')} onClick={() => setDeleting(r)}>
              <Trash2 />
            </IconButton>
          )}
        </SettingsRow>
      ))}
      {editing ? <RoleDialog d={d} role={editing === 'new' ? null : editing} onClose={() => setEditing(null)} onSaved={onSaved} /> : null}
      <AlertDialog
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(null)}
        title={t('work.role_delete')}
        description={deleting ? t('work.role_delete_body', { title: roleLabel(deleting.name, d.roles) }) : undefined}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => {
          if (!deleting) return
          const title = roleLabel(deleting.name, d.roles)
          void act('agents.delete_role', { name: deleting.name }).then((next) => onSaved(next, t('work.role_deleted', { title })))
        }}
      />
    </SettingsSection>
  )
}

function RoleDialog({ d, role, onClose, onSaved }: { d: WorkDesign; role: RoleSetting | null; onClose: () => void; onSaved: (next: WorkDesign | undefined, msg: string) => void }) {
  const t = useT()
  const isNew = !role
  const [name, setName] = React.useState(role?.name ?? '')
  const [title, setTitle] = React.useState(role?.title ?? '')
  const [model, setModel] = React.useState(role?.model ?? '')
  const [effort, setEffort] = React.useState<Effort>(role?.effort ?? '')
  const [rules, setRules] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const nameErr =
    !isNew || !name
      ? null
      : !ROLE_NAME.test(name)
        ? t('work.role_name_bad')
        : (BUILTIN_ROLES as readonly string[]).includes(name) || d.roles.some((r) => r.name === name)
          ? t('work.role_name_taken')
          : null
  const valid = isNew ? !!name && !nameErr && !!rules.trim() : true
  const save = async () => {
    setBusy(true)
    const next = await act('agents.save_role', {
      name: isNew ? name : role.name,
      ...(role?.builtin ? {} : { title: title.trim() }),
      model,
      effort,
      ...(isNew ? { rules: rules.trim() } : {}),
    })
    setBusy(false)
    if (!next) return
    onSaved(next, t('work.role_saved', { title: roleLabel(isNew ? name : role.name, next.roles) }))
    onClose()
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={isNew ? t('work.role_new') : t('work.role_edit')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!valid || busy} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <div className="grid grid-cols-2 gap-3">
            <Field label={t('work.role_name')} htmlFor="role-name" hint={isNew && !nameErr ? t('work.role_name_hint') : undefined} error={nameErr ?? undefined}>
              {isNew ? (
                <Input id="role-name" className="font-mono" value={name} onChange={(e) => setName(e.target.value.trim())} placeholder={ROLE_EXAMPLE} />
              ) : (
                <Input id="role-name" className="font-mono" value={role.name} disabled />
              )}
            </Field>
            <Field label={t('work.role_title')} htmlFor="role-title">
              {role?.builtin ? (
                <Input id="role-title" value={roleLabel(role.name)} disabled />
              ) : (
                <Input id="role-title" value={title} onChange={(e) => setTitle(e.target.value)} placeholder={name || undefined} />
              )}
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <Field label={t('common.model')}>
              <ModelPicker
                size="md"
                className="w-full"
                value={model || DEFAULT}
                onChange={(m) => setModel(m === DEFAULT ? '' : m)}
                models={modelOptions(withCurrent(d.chat_models, model || null))}
                special={[{ id: DEFAULT, label: t('work.role_model_default') }]}
                labels={pickerLabels(t('common.model'))}
                aria-label={t('common.model')}
              />
            </Field>
            <Field label={t('work.effort')}>
              <Select aria-label={t('work.effort')} value={effort || DEFAULT} onValueChange={(v) => setEffort(toEffort(v, d.efforts))} options={effortOptions(d.efforts)} />
            </Field>
          </div>
          {isNew ? (
            <Field label={t('work.role_rules')} hint={t('work.role_rules_hint')} htmlFor="role-rules">
              <Textarea id="role-rules" rows={6} value={rules} onChange={(e) => setRules(e.target.value)} />
            </Field>
          ) : null}
        </div>
      </DialogContent>
    </Dialog>
  )
}
