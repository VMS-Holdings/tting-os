// 역할 층: 역할마다 모델 · 켜고 끄기 · 든 스킬. 스킬을 누르면 그 자리에서 파일을 고치는 상세가 열린다.
import { AlertDialog, Badge, Button, ErrorLine, IconButton, SkeletonList, Switch, toast, cn } from '@tting-task-manager/ui'
import { ChevronDown, ChevronRight, Pencil, Plus, RotateCcw, TextCursorInput, Trash2, X } from 'lucide-react'
import * as React from 'react'
import type { ArgsOf } from '../../api'
import type { RoleMember, RoleSetting, RoleSkill, WorkDesign } from '../../api-types'
import { useT } from '../../i18n'
import { ModelEffortPicker } from '../../parts/ModelEffortPicker'
import { fromFields, toFields } from '../../parts/models'
import { roleAbout, roleLabel, skillAbout } from '../../parts/roles'
import { act, useLatest } from '../../shell/data'
import { SkillEditor } from '../settings/SkillEditor'
import { AddSkillDialog, type KeptSkill } from './AddSkillDialog'
import { approxTokens } from './format'
import { groupFold, isOpen, Layer, type LayerProps } from './layers'
import { filterRole, roleSkillKey, skillsToAdd } from './model'
import { HubRow, HubRowControls, ListBox } from './parts'
import { RoleDialog } from './RoleDialog'

type Ask = { kind: 'new' } | { kind: 'rename' | 'add' | 'reset' | 'delete' | 'rules'; role: RoleSetting }
type Save = (a: ArgsOf<'agents.save_role'>) => Promise<WorkDesign | undefined>

export function RolesLayer({ q, folding, onOpen, kept }: LayerProps & { kept: KeptSkill[] }) {
  const t = useT()
  const design = useLatest('agents.work', {}, { scopes: ['settings', 'agents', 'skills'] })
  const list = useLatest('role_skills.list', {}, { scopes: ['settings', 'skills'] })
  const [ask, setAsk] = React.useState<Ask | null>(null)
  const d = design.data
  const skills = list.data?.items ?? []
  const error = (d ? null : design.error) ?? (list.data ? null : list.error)
  const about = (name: string) => {
    const s = skills.find((x) => x.name === name)
    return s ? skillAbout(s) : ''
  }
  const label = (r: RoleSetting) => roleLabel(r.name, d?.roles)
  const rows = (d?.roles ?? []).flatMap((r) => {
    const members = filterRole(q, [r.name, label(r), roleAbout(r.name)], r.skills, about)
    return members ? [{ r, members }] : []
  })
  const save: Save = async (a) => {
    const next = await act('agents.save_role', a)
    if (next) design.set(next)
    return next
  }
  const drop = async (method: 'agents.reset_role' | 'agents.delete_role', r: RoleSetting, done: string) => {
    const next = await act(method, { name: r.name })
    if (!next) return
    design.set(next)
    toast(done, { level: 'ok' })
  }
  // 저장한 뒤에도 창이 지금 자료를 보게 이름으로 다시 찾는다
  const asked = ask && ask.kind !== 'new' ? (d?.roles.find((r) => r.name === ask.role.name) ?? ask.role) : null
  const role = asked ? label(asked) : ''

  return (
    <Layer
      id="roles"
      counts={d && list.data ? t('roles.counts', { roles: rows.length, skills: q.trim() ? new Set(rows.flatMap((x) => x.members.map((m) => m.name))).size : skills.length }) : undefined}
      q={q}
      folding={folding}
      actions={
        <Button size="sm" onClick={() => setAsk({ kind: 'new' })} data-testid="role-add">
          <Plus />
          {t('roles.add')}
        </Button>
      }
    >
      {error ? (
        <ErrorLine onRetry={() => (design.reload(), list.reload())} retryLabel={t('common.retry')}>
          {error}
        </ErrorLine>
      ) : !d || !list.data ? (
        <SkeletonList rows={6} />
      ) : (
        <div className="divide-y divide-line rounded-lg border border-line bg-panel">
          {rows.map(({ r, members }) => (
            <RoleRow
              key={r.name}
              r={r}
              d={d}
              label={label(r)}
              members={members}
              skills={skills}
              open={isOpen(folding, groupFold('roles', r.name), q)}
              onToggle={() => folding.toggle(groupFold('roles', r.name))}
              onOpen={onOpen}
              onAsk={setAsk}
              save={save}
            />
          ))}
        </div>
      )}

      {ask?.kind === 'new' || (ask?.kind === 'rename' && asked) ? <RoleDialog roles={d?.roles ?? []} role={asked} save={save} onClose={() => setAsk(null)} /> : null}
      {ask?.kind === 'rules' && asked ? <SkillEditor id={asked.skill} onClose={() => setAsk(null)} /> : null}
      {ask?.kind === 'add' && asked ? <AddSkillDialog role={asked.name} label={role} skills={skillsToAdd(skills, asked)} kept={kept} save={save} onOpen={onOpen} onClose={() => setAsk(null)} /> : null}
      <AlertDialog
        open={ask?.kind === 'reset'}
        onOpenChange={(o) => !o && setAsk(null)}
        title={t('roles.reset_title', { role })}
        description={t('roles.reset_body')}
        confirmLabel={t('roles.reset')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => asked && void drop('agents.reset_role', asked, t('roles.reset_done', { role }))}
      />
      <AlertDialog
        open={ask?.kind === 'delete'}
        onOpenChange={(o) => !o && setAsk(null)}
        title={t('roles.delete')}
        description={t('roles.delete_body', { title: role })}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => asked && void drop('agents.delete_role', asked, t('roles.deleted', { title: role }))}
      />
    </Layer>
  )
}

function RoleRow({ r, d, label, members, skills, open, onToggle, onOpen, onAsk, save }: { r: RoleSetting; d: WorkDesign; label: string; members: RoleMember[]; skills: RoleSkill[]; open: boolean; onToggle: () => void; onOpen: (key: string) => void; onAsk: (a: Ask) => void; save: Save }) {
  const t = useT()
  const about = roleAbout(r.name)
  return (
    <section data-role={r.name} data-on={r.enabled || undefined}>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-2 px-3 py-2">
        <h4 className="min-w-96 flex-1 font-normal">
          <button
            type="button"
            aria-expanded={open}
            onClick={onToggle}
            className="flex w-full min-w-0 cursor-default items-center gap-2 rounded-md px-1 py-1 text-left hover:bg-hover focus-visible:-outline-offset-2 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:text-ink2"
          >
            {open ? <ChevronDown /> : <ChevronRight />}
            <span className="min-w-0 flex-1">
              <span className="flex min-w-0 items-center gap-1.5">
                <span className="truncate text-sub font-medium text-ink">{label}</span>
                {r.builtin ? null : <Badge tone="accent">{t('roles.custom')}</Badge>}
                {r.changed ? <Badge>{t('work.skill_edited')}</Badge> : null}
                {r.enabled ? null : <Badge>{t('roles.off')}</Badge>}
              </span>
              {about ? <span className="block truncate text-meta text-ink2">{about}</span> : null}
            </span>
            <span data-role-count className="shrink-0 text-meta whitespace-nowrap text-ink2 tabular-nums">
              {t('roles.skills_on', { on: r.skills.filter((m) => m.on).length, all: r.skills.length })}
            </span>
          </button>
        </h4>
        <div className="ml-auto flex shrink-0 items-center gap-3">
          <ModelEffortPicker
            className="w-36"
            effortClassName="w-28"
            aria-label={`${label} · ${t('common.model')}`}
            value={fromFields(r.model, r.effort)}
            onChange={(v) => void save({ name: r.name, ...toFields(v) })}
            catalog={d}
            standing={d.areas.run.effort}
            follow={{ label: t('roles.model_default'), model: d.areas.run.model }}
          />
          <Switch checked={r.enabled} onCheckedChange={(on) => void save({ name: r.name, enabled: on })} aria-label={t('roles.use_role', { role: label })} />
        </div>
      </div>
      {open ? (
        <div className="flex flex-col gap-2 pr-3 pb-3 pl-9">
          {members.length ? (
            <ListBox>
              {members.map((m) => (
                <SkillRow key={m.name} m={m} s={skills.find((x) => x.name === m.name)} role={r.name} label={label} removable={r.skills.some((x) => !x.default)} onOpen={() => onOpen(roleSkillKey(m.name))} save={save} />
              ))}
            </ListBox>
          ) : (
            <p className="text-meta text-ink2">{t('roles.no_skills')}</p>
          )}
          <div className="flex flex-wrap items-center gap-1">
            <Button size="sm" variant="ghost" onClick={() => onAsk({ kind: 'add', role: r })} data-testid="role-add-skill">
              <Plus />
              {t('roles.add_skill')}
            </Button>
            <div className="ml-auto flex flex-wrap items-center justify-end gap-1">
              {r.builtin ? null : (
                <Button size="sm" variant="ghost" onClick={() => onAsk({ kind: 'rename', role: r })}>
                  <TextCursorInput />
                  {t('roles.rename')}
                </Button>
              )}
              <Button size="sm" variant="ghost" onClick={() => onAsk({ kind: 'rules', role: r })}>
                <Pencil />
                {t('roles.instructions')}
              </Button>
              {r.changed ? (
                <Button size="sm" variant="ghost" onClick={() => onAsk({ kind: 'reset', role: r })}>
                  <RotateCcw />
                  {t('roles.reset')}
                </Button>
              ) : null}
              {r.builtin ? null : (
                <Button size="sm" variant="ghost" onClick={() => onAsk({ kind: 'delete', role: r })}>
                  <Trash2 />
                  {t('roles.delete')}
                </Button>
              )}
            </div>
          </div>
        </div>
      ) : null}
    </section>
  )
}

function SkillRow({ m, s, role, label, removable, onOpen, save }: { m: RoleMember; s: RoleSkill | undefined; role: string; label: string; removable: boolean; onOpen: () => void; save: Save }) {
  const t = useT()
  const set = (on: boolean | null) => void save({ name: role, skills: { [m.name]: on } })
  const names = { role: label, skill: m.name }
  return (
    <HubRow data-role-skill={m.name} data-on={m.on || undefined} onOpen={onOpen}>
      <div className={cn('min-w-0 flex-1', !m.on && 'opacity-60')}>
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="truncate text-sub font-medium text-ink">{m.name}</span>
          {s?.custom || s?.edited ? <Badge tone="accent">{t(s.custom ? 'roles.mine' : 'work.skill_edited')}</Badge> : null}
        </div>
        <p className="mt-0.5 truncate text-meta text-ink2">{s ? skillAbout(s) : ''}</p>
      </div>
      {s ? <span className="shrink-0 text-meta whitespace-nowrap text-ink2 tabular-nums">{`${t('skillhub.col_tokens')} ${approxTokens(s.tokens)}`}</span> : null}
      <HubRowControls className="flex shrink-0 items-center gap-2">
        <Button size="sm" onClick={onOpen}>
          {t('work.edit')}
        </Button>
        <Switch checked={m.on} onCheckedChange={set} aria-label={t('roles.use_skill', names)} />
        {removable ? (
          <span className="flex w-7 justify-end">
            {m.default ? null : (
              <IconButton size="sm" label={t('roles.take_out', names)} onClick={() => set(null)}>
                <X />
              </IconButton>
            )}
          </span>
        ) : null}
      </HubRowControls>
    </HubRow>
  )
}
