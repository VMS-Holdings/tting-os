// 할 일을 그리는 부품: 한 줄(TaskRow) · 카드(TaskCard) · 붙은 정보 · 표시 · 번호 · ⋯ 메뉴. 할 일은 어느 화면에서든 이것으로만 그린다
import {
  AlertDialog,
  Badge,
  Checkbox,
  IconButton,
  KanbanCard,
  ListRow,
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
  toast,
} from '@tting-task-manager/ui'
import { MoreHorizontal } from 'lucide-react'
import * as React from 'react'
import { type Item, type LiveKind, type Priority, TASK_STATUSES, type TaskStatus } from '../api-types'
import { type MsgKey, t } from '../i18n'
import { act } from '../shell/data'
import type { MergeCard } from './merge'
import { go, taskRoute } from '../shell/nav'
import { pushUndo, pushUndoRef } from '../shell/undo'
import { isOverdue } from './due'
import { assigneeOf, findPerson, usePeople } from './people'
import { DueDialog, dueText, type FieldPatch, FieldMenus } from './task-fields'
import { planMove, shownStatus } from './shown-status'
import { belongsIn, refLabel, sourceName } from './task-source'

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

export function PriorityName({ priority }: { priority: Priority | null | undefined }) {
  if (priority !== 'urgent' && priority !== 'high') return null
  return (
    <span className="inline-flex shrink-0 items-center gap-1">
      <PriorityIcon priority={priority} />
      {priorityLabel(priority)}
    </span>
  )
}

/** 할 일 번호 (읽을 수 없는 긴 id 는 적지 않는다) */
export function TaskRef({ value }: { value: string | null | undefined }) {
  const label = refLabel(value)
  return label ? <span className="shrink-0 font-mono text-min text-ink2">{label}</span> : null
}

/** 할 일에 붙은 정보. 차례는 모든 화면이 같다: 우선순위 · 담당자(내가 아닐 때) · 기한 · 소속 · 출처 */
export function TaskMeta({ item }: { item: Item }) {
  const people = usePeople()
  const handle = assigneeOf(item)
  const who = handle ? findPerson(people, handle) : undefined
  const other = handle && !who?.me ? (who?.name ?? handle) : null
  const where = belongsIn(item)
  return (
    <>
      <PriorityName priority={item.priority_level} />
      {other ? <span data-assignee={handle}>{other}</span> : null}
      {item.due ? (
        <span className="inline-flex shrink-0 items-center gap-1">
          {isOverdue(item) ? <Dot tone="danger" label={t('common.overdue')} /> : null}
          {dueText(item.due)}
        </span>
      ) : null}
      {where ? <span className="truncate">{where}</span> : null}
      {item.source !== 'app' && item.source !== 'manual' ? <span>{sourceName(item.source)}</span> : null}
    </>
  )
}

const LIVE_LABEL: Record<LiveKind, MsgKey> = { approval: 'tasks.live_approval', question: 'tasks.live_question', result: 'tasks.live_result', answered: 'tasks.live_answered', interrupted: 'tasks.live_interrupted', working: 'tasks.live_working' }
export const liveLabel = (kind: LiveKind) => t(LIVE_LABEL[kind])

/** 할 일 · 대화 · Run 에 지금 붙는 표시. 내 답을 기다리거나 안 읽은 답 · 끊긴 답이 있으면 강조, 도는 중이면 옅게. `n` 은 둘 이상일 때만 적는다 */
export function LiveBadge({ kind, n = 1, className }: { kind: LiveKind | null | undefined; n?: number; className?: string }) {
  if (!kind) return null
  return (
    <Badge data-live={kind} tone={kind === 'working' ? 'neutral' : 'accent'} className={cn('shrink-0', className)}>
      {liveLabel(kind)}
      {n > 1 ? <span className="tabular-nums">{n}</span> : null}
    </Badge>
  )
}

/** 새 할 일의 정리 (서버 `meta.tidy`). 끝나면 표시가 없다 */
export function tidyOf(item: Pick<Item, 'ref'> & { meta?: Item['meta'] }): { state: 'waiting' | 'failed'; error: string | null } | null {
  const v = item.meta?.tidy as { state?: unknown; error?: string | null } | undefined
  return v?.state === 'waiting' || v?.state === 'failed' ? { state: v.state, error: v.error ?? null } : null
}

export const tidyLabel = (state: 'waiting' | 'failed') => t(`tasks.tidy_${state}`)

export function TidyBadge({ item, className }: { item: Parameters<typeof tidyOf>[0]; className?: string }) {
  const s = tidyOf(item)
  if (!s) return null
  const hint = s.state === 'waiting' ? t('tasks.tidy_waiting_hint') : t('tasks.tidy_failed_hint', { reason: s.error ?? '' }).trim()
  return (
    <Badge data-tidy={s.state} tone="neutral" title={hint} className={cn('shrink-0', className)}>
      {tidyLabel(s.state)}
    </Badge>
  )
}

/** 정리가 끝나지 않은 제목은 옅게 적는다 */
const titleNode = (item: Pick<Item, 'ref' | 'title'> & { meta?: Item['meta'] }) => {
  const title = item.title ?? t('tasks.untitled')
  return tidyOf(item)?.state === 'waiting' ? <span className="text-ink2">{title}</span> : title
}

export async function tidyAgain(item: Pick<Item, 'ref'>): Promise<void> {
  await act('app.tidy', { ref: item.ref })
}

/** 옮긴 뒤의 말. 기다리는 할 일은 답할 때까지 「검토」에 남으니 까닭과 갈 곳을 말한다 */
export const movedText = (status: TaskStatus, held: boolean) =>
  held ? t('tasks.move_held', { review: statusLabel('in_review'), status: statusLabel(status) }) : t('common.moved', { status: statusLabel(status) })

/** `waits`: 승인 · 결과 확인을 기다려 「검토」에 보이는 할 일 */
export async function moveTask(item: Item, status: TaskStatus, waits = false): Promise<void> {
  const plan = planMove(item.status, waits, status)
  if (!plan) return
  if (!plan.save) return void toast(movedText(status, plan.held), { level: 'info' })
  const r = await act('app.move', { ref: item.ref, status })
  if (r) pushUndoRef(movedText(status, plan.held), item.ref)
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
  open: (item: Pick<Item, 'ref'>) => void
  move: (item: Item, status: TaskStatus, waits?: boolean) => Promise<void>
  decide: (item: Item, action: 'tomorrow' | 'today' | 'ignore') => Promise<void>
  update: (item: Item, patch: FieldPatch) => Promise<void>
  tidy: (item: Item) => Promise<void>
  /** 주면 확인 창을 이 함수가 맡는다 (플러그인 칸은 셸이 띄운다) */
  remove?: (item: Item) => Promise<void>
}

export const shellTaskOps: TaskOps = { open: (i) => go(taskRoute(i.ref)), move: moveTask, decide: decideTask, update: updateTask, tidy: tidyAgain }

/** ⋯ 메뉴 */
export function TaskMenu({ item, waits = false, ops = shellTaskOps }: { item: Item; waits?: boolean; ops?: TaskOps }) {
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
          {tidyOf(item)?.state === 'failed' ? <MenuItem onSelect={() => void ops.tidy(item)}>{t('tasks.tidy_again')}</MenuItem> : null}
          <MenuSub>
            <MenuSubTrigger>{t('common.move_to')}</MenuSubTrigger>
            <MenuSubContent>
              <MenuRadioGroup value={shownStatus(item.status, waits) ?? ''} onValueChange={(v) => {
                  const to = TASK_STATUSES.find((c) => c === v)
                  if (to) void ops.move(item, to, waits)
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

const MergeCheck = ({ merge, item }: { merge: MergeCard; item: Pick<Item, 'ref' | 'title'> }) => (
  <span className="inline-flex" onClick={(e) => e.stopPropagation()}>
    <Checkbox checked={merge.checked} onCheckedChange={merge.onToggle} aria-label={item.title ?? item.ref} />
  </span>
)

/** 보드 카드. merge 를 주면 왼쪽에 체크 */
export function TaskCard({
  item,
  live,
  waits,
  merge,
  ops = shellTaskOps,
  onDragStart,
  onDragEnd,
}: {
  item: Item
  live?: LiveKind
  waits?: boolean
  merge?: MergeCard
  ops?: TaskOps
  onDragStart?: () => void
  onDragEnd?: () => void
}) {
  return (
    <KanbanCard
      data-task-card
      dragRef={merge ? undefined : item.ref}
      onDragStart={onDragStart}
      onDragEnd={onDragEnd}
      title={titleNode(item)}
      selected={merge?.keep}
      meta={<TaskMeta item={item} />}
      menu={merge ? undefined : <TaskMenu item={item} waits={waits} ops={ops} />}
      leading={merge ? <MergeCheck merge={merge} item={item} /> : undefined}
      onClick={() => (merge ? merge.onToggle() : ops.open(item))}
    >
      {live || tidyOf(item) ? (
        <span className="mt-1.5 flex flex-wrap items-center gap-1">
          <TidyBadge item={item} />
          <LiveBadge kind={live} />
        </span>
      ) : null}
    </KanbanCard>
  )
}

type TaskRowProps = Omit<React.ComponentProps<typeof ListRow>, 'size' | 'leading' | 'title' | 'subtitle' | 'meta' | 'actions'> & {
  live?: LiveKind
  /** 승인 · 결과 확인을 기다린다: 상태를 「검토」로 그린다 */
  waits?: boolean
  /** 줄 오른쪽 끝에 화면마다 다른 것 (번호 · 시각) */
  trail?: React.ReactNode
  merge?: MergeCard
  ops?: TaskOps
} & ({ size?: 'md'; item: Item; note?: undefined } | { size: 'sm'; item: Pick<Item, 'ref' | 'title' | 'status'>; note?: React.ReactNode })

/**
 * 할 일 한 줄. 차례: 상태 → 제목 → 붙은 정보 → 표시 · `trail` → ⋯.
 * `sm` 은 좁은 칸에서 쓰고 둘째 줄에 표시 · 번호 · `note` 만 적는다.
 */
export function TaskRow(props: TaskRowProps) {
  const full = props.size === 'sm' ? null : props.item
  const { item, size, live, waits = false, trail, merge, note, ops = shellTaskOps, ...p } = props
  const brief = live || note || refLabel(item.ref)
  return (
    <ListRow
      size={size}
      leading={
        <span className="flex items-center gap-2.5">
          {merge ? <MergeCheck merge={merge} item={item} /> : null}
          <StatusIcon status={shownStatus(item.status, waits)} />
        </span>
      }
      selected={merge?.keep}
      title={titleNode(item)}
      subtitle={
        full ? (
          <span className="flex min-w-0 items-center gap-2">
            <TaskMeta item={full} />
          </span>
        ) : brief ? (
          <span className="flex min-w-0 items-center gap-1.5">
            <LiveBadge kind={live} />
            <TaskRef value={item.ref} />
            {note ? <span className="truncate">{note}</span> : null}
          </span>
        ) : undefined
      }
      meta={
        full ? (
          <>
            <TidyBadge item={full} />
            <LiveBadge kind={live} />
            {trail}
          </>
        ) : (
          trail
        )
      }
      actions={full && !merge ? <TaskMenu item={full} waits={waits} ops={ops} /> : undefined}
      onClick={() => (merge ? merge.onToggle() : ops.open(item))}
      {...p}
    />
  )
}
