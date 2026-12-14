// 예약 Run (스케줄러) 목록 · 행 · 편집 창. 트리거 화면과 설정 → 배치 작업이 같이 쓴다.
import {
  AlertDialog,
  Badge,
  Button,
  Card,
  Dialog,
  DialogContent,
  EmptyState,
  ErrorLine,
  Field,
  IconButton,
  Input,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  ModelPicker,
  Select,
  SkeletonList,
  Switch,
  Textarea,
  WeekdayPicker,
} from '@tting-os/ui'
import { CalendarClock, MoreHorizontal, Repeat } from 'lucide-react'
import * as React from 'react'
import type { RoleSetting, Schedule } from '../../api-types'
import { shortDate, useT } from '../../i18n'
import { modelLabel, modelOptions, pickerLabels, withCurrent } from '../../parts/models'
import { roleLabel, roleOptions, useRoles } from '../../parts/roles'
import { act, useLatest } from '../../shell/data'
import { draftOf, nextLabel, RecurField, recurLabel, recurOf, weekdayLabels } from './recur'
import { fmtMinute, toLocal } from './time'

export const useSchedules = (active: boolean) => useLatest('schedules.list', {}, { active, scopes: ['schedules'] })

/** 예전 서버가 recur 를 안 줘도 weekdays · at_minute 로 읽는다 */
const recurOfSchedule = (s: Schedule) => s.recur ?? { kind: 'weekly' as const, weekdays: s.weekdays, at_minute: s.at_minute }

export function ScheduleList({
  q,
  active,
  onEdit,
}: {
  q: ReturnType<typeof useSchedules>
  active: boolean
  onEdit: (s: Schedule) => void
}) {
  const t = useT()
  const roles = useRoles(active)
  if (q.error && !q.data) return <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>{q.error}</ErrorLine>
  if (!q.data) return <SkeletonList />
  if (!q.data.items.length) return <EmptyState icon={<CalendarClock />} title={t('trigger.no_schedules')} compact />
  return (
    <div className="flex flex-col gap-2">
      {q.data.items.map((s) => (
        <ScheduleRow key={s.id} s={s} roles={roles} onEdit={() => onEdit(s)} reload={q.reload} />
      ))}
    </div>
  )
}

function ScheduleRow({ s, roles, onEdit, reload }: { s: Schedule; roles: RoleSetting[]; onEdit: () => void; reload: () => void }) {
  const t = useT()
  const [del, setDel] = React.useState(false)
  const recur = recurOfSchedule(s)
  const save = (enabled: boolean) =>
    act('schedules.save', {
      id: s.id,
      title: s.title,
      note: s.note ?? '',
      weekdays: s.weekdays,
      at_minute: s.at_minute,
      recur,
      enabled,
      ...(s.role ? { role: s.role } : {}),
      ...(s.model ? { model: s.model } : {}),
    }).then((r) => r && reload())
  const local = recur.kind === 'weekly' ? toLocal(recur.weekdays, recur.at_minute) : null
  const next = s.enabled ? nextLabel(s.next_at) : null
  return (
    <Card interactive className="flex items-start gap-4 px-4 py-3" onClick={onEdit}>
      <div className="w-16 shrink-0 pt-0.5">
        {local ? (
          <div className="text-body font-semibold text-ink tabular-nums">{fmtMinute(local.minute)}</div>
        ) : (
          <Repeat className="size-4 text-ink2" aria-hidden />
        )}
      </div>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className="truncate text-sub font-medium text-ink">{s.title}</span>
          {s.role ? <Badge tone="outline">{roleLabel(s.role, roles)}</Badge> : null}
        </div>
        {s.note ? <p className="mt-0.5 line-clamp-2 text-meta text-ink2">{s.note}</p> : null}
        <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1 text-meta text-ink2">
          {local ? (
            <WeekdayPicker value={local.weekdays} labels={weekdayLabels()} aria-label={t('trigger.weekdays')} />
          ) : (
            <span className="font-medium text-ink">{recurLabel(recur)}</span>
          )}
          {s.model ? <span>{modelLabel(s.model)}</span> : null}
          {next ? <span>{next}</span> : null}
          <span>{s.last_fired ? t('trigger.last_fired', { date: shortDate(s.last_fired) }) : t('trigger.never_fired')}</span>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-1" onClick={(e) => e.stopPropagation()}>
        <Switch checked={s.enabled} onCheckedChange={(on) => void save(on)} aria-label={t('trigger.enabled')} />
        <Menu>
          <MenuTrigger asChild>
            <IconButton label={t('common.menu')} noTooltip>
              <MoreHorizontal />
            </IconButton>
          </MenuTrigger>
          <MenuContent>
            <MenuItem onSelect={onEdit}>{t('common.edit')}</MenuItem>
            <MenuSeparator />
            <MenuItem danger onSelect={() => setDel(true)}>
              {t('trigger.delete_schedule')}
            </MenuItem>
          </MenuContent>
        </Menu>
      </div>
      <AlertDialog
        open={del}
        onOpenChange={setDel}
        title={t('trigger.delete_schedule')}
        description={t('trigger.delete_confirm', { title: s.title })}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void act('schedules.delete', { id: s.id }).then((r) => r !== undefined && reload())}
      />
    </Card>
  )
}

const NO_ROLE = 'none'

export function ScheduleDialog({ initial, active, onClose, onSaved }: { initial: Partial<Schedule>; active: boolean; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const agents = useLatest('agents.overview', {}, { active })
  const roles = useRoles(active)
  const [title, setTitle] = React.useState(initial.title ?? '')
  const [note, setNote] = React.useState(initial.note ?? '')
  const [draft, setDraft] = React.useState(() =>
    draftOf(initial.recur ?? (initial.weekdays ? { kind: 'weekly', weekdays: initial.weekdays, at_minute: initial.at_minute ?? 0 } : undefined)),
  )
  const [role, setRole] = React.useState(initial.role ?? NO_ROLE)
  const [model, setModel] = React.useState<string | undefined>(initial.model ?? undefined)
  const [enabled, setEnabled] = React.useState(initial.enabled ?? true)
  const recur = recurOf(draft)
  const valid = !!title.trim() && !!note.trim() && recur !== null
  // 지워진 내 역할로 잡힌 예약도 그 이름을 그대로 보여 준다
  const roleList = role === NO_ROLE || roles.some((r) => r.name === role) ? roles : [...roles, { name: role, title: role, builtin: false, model: '', effort: '' as const, skill: '' }]
  const save = async () => {
    if (!valid || !recur) return
    const r = await act('schedules.save', {
      ...(initial.id ? { id: initial.id } : {}),
      title: title.trim(),
      note: note.trim(),
      weekdays: recur.kind === 'weekly' ? recur.weekdays : [],
      at_minute: recur.kind === 'weekly' ? recur.at_minute : 0,
      recur,
      enabled,
      ...(role !== NO_ROLE ? { role } : {}),
      ...(model ? { model } : {}),
    })
    if (r) {
      onSaved()
      onClose()
    }
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={initial.id ? t('trigger.edit_schedule') : t('trigger.new_schedule')}
        closeLabel={t('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!valid} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <Field label={t('trigger.schedule_title')} htmlFor="sc-title">
            <Input id="sc-title" value={title} onChange={(e) => setTitle(e.target.value)} />
          </Field>
          <Field label={t('trigger.note')} htmlFor="sc-note">
            <Textarea id="sc-note" rows={4} value={note} onChange={(e) => setNote(e.target.value)} />
          </Field>
          <RecurField value={draft} onChange={setDraft} idPrefix="sc" />
          <div className="grid grid-cols-2 gap-3">
            <Field label={t('trigger.role')}>
              <Select
                aria-label={t('trigger.role')}
                value={role}
                onValueChange={setRole}
                options={[{ value: NO_ROLE, label: t('trigger.role_none') }, ...roleOptions(roleList)]}
              />
            </Field>
            <Field label={t('common.model')}>
              <ModelPicker
                size="md"
                className="w-full"
                value={model}
                onChange={setModel}
                models={modelOptions(withCurrent(agents.data?.chat_models ?? [], model))}
                labels={pickerLabels(t('trigger.model_default'))}
                aria-label={t('common.model')}
              />
            </Field>
          </div>
          <Field inline label={t('trigger.enabled')}>
            <Switch checked={enabled} onCheckedChange={setEnabled} aria-label={t('trigger.enabled')} />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}
