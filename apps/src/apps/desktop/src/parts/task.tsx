// 할 일 카드 · ⋯ 메뉴 · 상태 색 (Today · Tasks · Members 공용)
import {
  AlertDialog,
  Badge,
  Checkbox,
  IconButton,
  KanbanCard,
  Menu,
  MenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSub,
  MenuSubContent,
  MenuSubTrigger,
  MenuTrigger,
  Dot,
  cn,
} from '@tting-os/ui'
import { MoreHorizontal } from 'lucide-react'
import * as React from 'react'
import { type Item, type LiveKind, type Priority, TASK_STATUSES, type TaskStatus } from '../api-types'
import { localDay, shortDate, t } from '../i18n'
import { act } from '../shell/data'
import type { MergeCard } from './merge'
import { go, taskRoute } from '../shell/nav'
import { pushUndo, pushUndoRef } from '../shell/undo'
import { assigneeOf, findPerson, usePeople } from './people'
import { DueDialog, type FieldPatch, FieldMenus } from './task-fields'
import { sourceName } from './task-source'

export const statusLabel = (s: TaskStatus | null | undefined) => t(`common.status_${s ?? 'todo'}`)
const priorityLabel = (p: Priority | null | undefined) => t(`common.priority_${p ?? 'none'}`)

const ICON = 'size-3.5 shrink-0'

/** 할 일 상태 아이콘. 색만으로 전하지 않도록 label 을 단다 */
export function StatusIcon({ status, className }: { status: TaskStatus | null | undefined; className?: string }) {
  const s = status ?? 'todo'
  const label = statusLabel(s)
  const cls = cn(ICON, className)
  const ring = (tone: string, dashed?: boolean) => (
    <circle cx="7" cy="7" r="5.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeDasharray={dashed ? '2 1.6' : undefined} className={tone} />
  )
  // 원 안을 시계 방향으로 frac 만큼 채운 부채꼴
  const pie = (frac: number) => {
    const a = frac * 2 * Math.PI
    const x = 7 + 3.5 * Math.sin(a)
    const y = 7 - 3.5 * Math.cos(a)
    return <path d={`M7 7 L7 3.5 A3.5 3.5 0 ${frac > 0.5 ? 1 : 0} 1 ${x.toFixed(2)} ${y.toFixed(2)} Z`} fill="currentColor" />
  }
  return (
    <svg viewBox="0 0 14 14" role="img" aria-label={label} className={cls} data-status={s}>
      <title>{label}</title>
      {s === 'backlog' ? <g className="text-ink2">{ring('', true)}</g> : null}
      {s === 'todo' ? <g className="text-ink">{ring('')}</g> : null}
      {s === 'in_progress' ? (
        <g className="text-warn">
          {ring('')}
          {pie(0.5)}
        </g>
      ) : null}
      {s === 'in_review' ? (
        <g className="text-ok">
          {ring('')}
          {pie(0.75)}
        </g>
      ) : null}
      {s === 'done' ? (
        <g className="text-task-done">
          <circle cx="7" cy="7" r="6.25" fill="currentColor" />
          <path d="M4.4 7.2 6.2 9 9.7 5.3" fill="none" stroke="var(--bg)" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </g>
      ) : null}
      {s === 'canceled' ? <g className="text-ink2">{ring('')}</g> : null}
    </svg>
  )
}

/** 상태 아이콘 + 이름 (칸 머리 · 묶음 머리) */
export function StatusName({ status }: { status: TaskStatus | null | undefined }) {
  return (
    <span className="inline-flex items-center gap-1.5">
      <StatusIcon status={status} />
      {statusLabel(status)}
    </span>
  )
}

/** 우선순위 막대 아이콘. 긴급은 느낌표 칸, 없음은 --- */
function PriorityIcon({ priority, className }: { priority: Priority | null | undefined; className?: string }) {
  const p = priority ?? 'none'
  const label = priorityLabel(p)
  const lit = p === 'high' ? 3 : p === 'medium' ? 2 : p === 'low' ? 1 : 0
  return (
    <svg viewBox="0 0 14 14" role="img" aria-label={label} className={cn(ICON, p === 'urgent' ? 'text-danger' : 'text-ink2', className)}>
      <title>{label}</title>
      {p === 'urgent' ? (
        <>
          <rect x="1" y="1" width="12" height="12" rx="3" fill="currentColor" />
          <path d="M7 3.8v4M7 10.2v.01" stroke="var(--bg)" strokeWidth="1.6" strokeLinecap="round" />
        </>
      ) : p === 'none' ? (
        <path d="M2 7h2M6 7h2M10 7h2" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      ) : (
        [0, 1, 2].map((i) => (
          <rect key={i} x={1.5 + i * 4} y={9 - i * 3} width="3" height={4 + i * 3} rx="0.8" fill="currentColor" opacity={i < lit ? 1 : 0.3} />
        ))
      )}
    </svg>
  )
}

export { sourceName }

/** 카드 아래 한 줄: 담당자(내가 아닐 때) · 출처 · 기한 · 우선순위 · 주제 */
export function TaskMeta({ item, showStatus }: { item: Item; showStatus?: boolean }) {
  const overdue = item.due && item.status !== 'done' && item.due <= localDay()
  const topic = typeof item.meta.topic === 'string' ? item.meta.topic : null
  const people = usePeople()
  const handle = assigneeOf(item)
  const who = handle ? findPerson(people, handle) : undefined
  const other = handle && !who?.me ? (who?.name ?? handle) : null
  return (
    <>
      {showStatus ? (
        <span className="inline-flex items-center gap-1">
          <StatusIcon status={item.status} />
          {statusLabel(item.status)}
        </span>
      ) : null}
      {item.priority_level === 'urgent' || item.priority_level === 'high' ? (
        <span className="inline-flex items-center gap-1">
          <PriorityIcon priority={item.priority_level} />
          {priorityLabel(item.priority_level)}
        </span>
      ) : null}
      {other ? <span data-assignee={handle}>{other}</span> : null}
      {item.due ? (
        <span className="inline-flex items-center gap-1">
          {overdue ? <Dot tone="danger" label={t('common.overdue')} /> : null}
          {t('common.due', { date: shortDate(item.due) })}
        </span>
      ) : null}
      {item.source !== 'app' && item.source !== 'manual' ? <span>{sourceName(item.source)}</span> : null}
      {topic ? <span className="truncate">{topic}</span> : null}
    </>
  )
}

export async function moveTask(item: Item, status: TaskStatus): Promise<void> {
  if (item.status === status) return
  const r = await act('app.move', { ref: item.ref, status })
  if (r) pushUndoRef(t('common.moved', { status: statusLabel(status) }), item.ref)
}

async function decideTask(item: Item, action: 'tomorrow' | 'today' | 'ignore'): Promise<void> {
  const r = await act('app.decide', { ref: item.ref, action })
  const label = action === 'tomorrow' ? 'tasks.decided_tomorrow' : action === 'ignore' ? 'tasks.decided_ignore' : 'tasks.decided_today'
  if (r !== undefined) pushUndoRef(t(label), item.ref)
}

/** 담당자 · 기한 · 프로젝트를 고친다. 되돌리기는 앞의 값으로 다시 고친다 */
export async function updateTask(item: Item, patch: FieldPatch): Promise<void> {
  const prev: FieldPatch = {}
  if (patch.assignee !== undefined) prev.assignee = assigneeOf(item) ?? ''
  if (patch.due !== undefined) prev.due = item.due ?? ''
  if (patch.project !== undefined) prev.project = item.project ?? ''
  const r = await act('app.update', { ref: item.ref, ...patch })
  if (r) pushUndo(t('common.saved'), () => act('app.update', { ref: item.ref, ...prev }))
}

async function deleteTask(item: Item): Promise<void> {
  const r = await act('app.delete', { ref: item.ref })
  if (r !== undefined) pushUndoRef(t('common.deleted'), item.ref)
}

/** 할 일 동작. 플러그인 보기 칸은 셸 메시지(host · open_task)로 바꿔 끼운다 */
export interface TaskOps {
  open: (item: Item) => void
  move: (item: Item, status: TaskStatus) => Promise<void>
  decide: (item: Item, action: 'tomorrow' | 'today' | 'ignore') => Promise<void>
  update: (item: Item, patch: FieldPatch) => Promise<void>
  /** 주면 확인 창을 이 함수가 맡는다 (플러그인 칸은 셸이 띄운다) */
  remove?: (item: Item) => Promise<void>
}

export const shellTaskOps: TaskOps = { open: (i) => go(taskRoute(i.ref)), move: moveTask, decide: decideTask, update: updateTask }

/** ⋯ 메뉴 */
export function TaskMenu({ item, ops = shellTaskOps }: { item: Item; ops?: TaskOps }) {
  const [confirm, setConfirm] = React.useState(false)
  const [picking, setPicking] = React.useState(false)
  return (
    <>
      <Menu>
        <MenuTrigger asChild>
          <IconButton label={t('common.menu')} noTooltip size="sm">
            <MoreHorizontal />
          </IconButton>
        </MenuTrigger>
        <MenuContent>
          <MenuItem onSelect={() => ops.open(item)}>{t('common.chat_about')}</MenuItem>
          <MenuSub>
            <MenuSubTrigger>{t('common.move_to')}</MenuSubTrigger>
            <MenuSubContent>
              <MenuRadioGroup value={item.status ?? ''} onValueChange={(v) => {
                  const to = TASK_STATUSES.find((c) => c === v)
                  if (to) void ops.move(item, to)
                }}>
                {TASK_STATUSES.map((s) => (
                  <MenuRadioItem key={s} value={s}>
                    <StatusIcon status={s} />
                    {statusLabel(s)}
                  </MenuRadioItem>
                ))}
              </MenuRadioGroup>
            </MenuSubContent>
          </MenuSub>
          <FieldMenus item={item} onChange={(p) => void ops.update(item, p)} onPickDate={() => setPicking(true)} />
          <MenuSeparator />
          <MenuItem onSelect={() => void ops.decide(item, 'today')}>{t('tasks.decide_today')}</MenuItem>
          <MenuItem onSelect={() => void ops.decide(item, 'tomorrow')}>{t('tasks.decide_tomorrow')}</MenuItem>
          <MenuItem onSelect={() => void ops.decide(item, 'ignore')}>{t('tasks.decide_ignore')}</MenuItem>
          <MenuSeparator />
          <MenuItem danger onSelect={() => (ops.remove ? void ops.remove(item) : setConfirm(true))}>
            {t('common.delete')}
          </MenuItem>
        </MenuContent>
      </Menu>
      <AlertDialog
        open={confirm}
        onOpenChange={setConfirm}
        title={t('tasks.delete_title')}
        description={item.title ?? ''}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void deleteTask(item)}
      />
      {picking ? <DueDialog value={item.due} onClose={() => setPicking(false)} onPick={(due) => void ops.update(item, { due })} /> : null}
    </>
  )
}

/** 보드 카드. merge 를 주면 왼쪽에 체크 */
export function TaskCard({
  item,
  merge,
  showStatus,
  extra,
  ops = shellTaskOps,
  onDragStart,
  onDragEnd,
}: {
  item: Item
  merge?: MergeCard
  showStatus?: boolean
  extra?: React.ReactNode
  ops?: TaskOps
  onDragStart?: () => void
  onDragEnd?: () => void
}) {
  return (
    <KanbanCard
      dragRef={merge ? undefined : item.ref}
      onDragStart={onDragStart}
      onDragEnd={onDragEnd}
      title={item.title ?? t('tasks.untitled')}
      selected={merge?.keep}
      meta={<TaskMeta item={item} showStatus={showStatus} />}
      menu={merge ? undefined : <TaskMenu item={item} ops={ops} />}
      leading={
        merge ? (
          <Checkbox checked={merge.checked} onCheckedChange={merge.onToggle} aria-label={item.title ?? item.ref} />
        ) : undefined
      }
      onClick={() => (merge ? merge.onToggle() : ops.open(item))}
    >
      {extra}
    </KanbanCard>
  )
}

const LIVE_LABEL = { approval: 'tasks.live_approval', question: 'tasks.live_question', result: 'tasks.live_result', working: 'tasks.live_working' } as const

/** 할 일에 붙는 표시: 내 답을 기다리면 강조, 도는 중이면 옅게 */
export function LiveBadge({ kind, className }: { kind: LiveKind | undefined; className?: string }) {
  if (!kind) return null
  return (
    <Badge data-live={kind} tone={kind === 'working' ? 'neutral' : 'accent'} className={className}>
      {t(LIVE_LABEL[kind])}
    </Badge>
  )
}
