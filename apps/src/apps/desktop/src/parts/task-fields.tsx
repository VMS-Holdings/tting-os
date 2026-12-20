// 할 일의 담당자 · 기한 · 프로젝트를 그 자리에서 고르는 작은 단추와, ⋯ 메뉴에 넣는 하위 메뉴.
import { Button, Dialog, DialogContent, Dot, Input, Menu, MenuContent, MenuItem, MenuLabel, MenuRadioGroup, MenuRadioItem, MenuSeparator, MenuSub, MenuSubContent, MenuSubTrigger, MenuTrigger, Popover, PopoverContent, PopoverTrigger } from '@tting-task-manager/ui'
import { CalendarDays, FolderClosed, UserRound } from 'lucide-react'
import * as React from 'react'
import type { Item, TaskStatus, Workspace } from '../api-types'
import { localDay, shortDate, t, useT } from '../i18n'
import { dueChoices, isOverdue, localToday } from './due'
import { useLatest } from '../shell/data'
import { assigneeOf, findPerson, usePeople, type Who } from './people'
import { isLocalSource, projectName, sourceName } from './task-source'

/** 고친 값. 빈 문자열은 지운다 */
export interface FieldPatch {
  assignee?: string
  due?: string
  project?: string
}

export const dueText = (due: string): string => (due === localToday() ? t('common.due_today') : t('common.due', { date: shortDate(due) }))

const NONE = '\u0000none'

const personLabel = (p: Who) => (p.me ? t('tasks.assignee_me_named', { name: p.name }) : p.name)

/** 담당자 이름. 비어 있으면 나 */
export function assigneeLabel(people: Who[], handle: string | null): string {
  const p = findPerson(people, handle)
  if (p) return p.me ? t('tasks.assignee_me') : p.name
  return handle ?? t('tasks.assignee_me')
}

function PeopleItems({ value, people, onPick }: { value: string | null; people: Who[]; onPick: (handle: string) => void }) {
  const tr = useT()
  if (!people.length) return <MenuItem disabled>{tr('tasks.assignee_no_people')}</MenuItem>
  const cur = findPerson(people, value)?.handle ?? ''
  return (
    <MenuRadioGroup value={cur} onValueChange={(v) => v !== cur && onPick(v)}>
      {people.map((p) => (
        <MenuRadioItem key={p.handle} value={p.handle}>
          {personLabel(p)}
        </MenuRadioItem>
      ))}
    </MenuRadioGroup>
  )
}

function ProjectItems({ value, projects, onPick }: { value: string | null; projects: string[]; onPick: (name: string) => void }) {
  const tr = useT()
  const names = value && !projects.includes(value) ? [...projects, value] : projects
  return (
    <MenuRadioGroup value={value ?? NONE} onValueChange={(v) => v !== (value ?? NONE) && onPick(v === NONE ? '' : v)}>
      {names.map((n) => (
        <MenuRadioItem key={n} value={n}>
          {n}
        </MenuRadioItem>
      ))}
      <MenuRadioItem value={NONE}>{tr('tasks.project_none')}</MenuRadioItem>
    </MenuRadioGroup>
  )
}

/** 밖에서 온 할 일은 이 앱 안의 값만 바뀐다 */
function LocalOnly({ source }: { source?: string }) {
  const tr = useT()
  if (!source || isLocalSource(source)) return null
  return <p className="max-w-56 px-2 py-1 text-meta text-ink2">{tr('tasks.local_only', { source: sourceName(source) })}</p>
}

export function AssigneeField({ value, source, onChange }: { value: string | null; source?: string; onChange: (handle: string) => void }) {
  const tr = useT()
  const people = usePeople()
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" aria-label={tr('tasks.assignee_is', { name: assigneeLabel(people, value) })} data-testid="task-assignee">
          <UserRound />
          {assigneeLabel(people, value)}
        </Button>
      </MenuTrigger>
      <MenuContent align="start">
        <MenuLabel>{tr('tasks.assignee')}</MenuLabel>
        <PeopleItems value={value} people={people} onPick={onChange} />
        <LocalOnly source={source} />
      </MenuContent>
    </Menu>
  )
}

/** `status` 를 주면 지난 기한에 점을 단다 (아직 만들지 않은 할 일에는 주지 않는다) */
export function DueField({ value, status, source, onChange }: { value: string | null; status?: TaskStatus | null; source?: string; onChange: (date: string) => void }) {
  const tr = useT()
  const [open, setOpen] = React.useState(false)
  const pick = (date: string) => {
    setOpen(false)
    if (date !== (value ?? '')) onChange(date)
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost" data-testid="task-due">
          <CalendarDays />
          {status !== undefined && isOverdue({ due: value, status }) ? <Dot tone="danger" label={tr('common.overdue')} /> : null}
          {value ? dueText(value) : tr('tasks.due_none')}
        </Button>
      </PopoverTrigger>
      <PopoverContent className="flex w-field-sm flex-col gap-2">
        <div className="flex flex-wrap gap-1">
          {dueChoices().map((c) => (
            <Button key={c.id} size="sm" variant={c.date === value ? 'accent' : 'secondary'} onClick={() => pick(c.date)}>
              {tr(`tasks.due_${c.id}`)}
            </Button>
          ))}
        </div>
        <Input type="date" size="sm" value={value ?? ''} aria-label={tr('tasks.due_pick')} onChange={(e) => e.target.value && pick(e.target.value)} />
        {value ? (
          <Button size="sm" variant="ghost" className="self-start" onClick={() => pick('')} data-testid="task-due-clear">
            {tr('tasks.due_clear')}
          </Button>
        ) : null}
        <LocalOnly source={source} />
      </PopoverContent>
    </Popover>
  )
}

/** 그 workspace 의 프로젝트 이름들 */
export function useProjects(workspace: string | null | undefined): string[] {
  const list = useLatest('workspaces.list', {}, { scopes: ['settings', 'projects'] }).data?.items
  return React.useMemo(() => projectsOf(list, workspace), [list, workspace])
}

export const projectsOf = (list: Workspace[] | undefined, workspace: string | null | undefined): string[] =>
  ((workspace ? list?.find((w) => w.name === workspace) : list?.[0])?.projects ?? []).map((p) => p.name)

/** 프로젝트가 없는 workspace 에서는 보이지 않는다 (이미 정해진 값이 있으면 보인다) */
export function ProjectField({ value, workspace, source, onChange }: { value: string | null; workspace?: string | null; source?: string; onChange: (name: string) => void }) {
  const tr = useT()
  const projects = useProjects(workspace)
  const cur = projectName(value, workspace)
  if (!projects.length && !cur) return null
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" aria-label={tr('tasks.project_is', { name: cur ?? tr('tasks.project_none') })} data-testid="task-project">
          <FolderClosed />
          {cur ?? tr('tasks.project_none')}
        </Button>
      </MenuTrigger>
      <MenuContent align="start">
        <MenuLabel>{tr('tasks.project')}</MenuLabel>
        <ProjectItems value={cur} projects={projects} onPick={onChange} />
        <LocalOnly source={source} />
      </MenuContent>
    </Menu>
  )
}

/** ⋯ 메뉴의 담당자 · 기한 · 프로젝트 하위 메뉴 */
export function FieldMenus({ item, onChange, onPickDate }: { item: Item; onChange: (p: FieldPatch) => void; onPickDate: () => void }) {
  const tr = useT()
  const people = usePeople()
  const projects = useProjects(item.workspace)
  const project = projectName(item.project, item.workspace)
  return (
    <>
      <MenuSub>
        <MenuSubTrigger>{tr('tasks.assignee')}</MenuSubTrigger>
        <MenuSubContent>
          <PeopleItems value={assigneeOf(item)} people={people} onPick={(assignee) => onChange({ assignee })} />
        </MenuSubContent>
      </MenuSub>
      <MenuSub>
        <MenuSubTrigger>{tr('tasks.due')}</MenuSubTrigger>
        <MenuSubContent>
          {dueChoices().map((c) => (
            <MenuItem key={c.id} onSelect={() => onChange({ due: c.date })}>
              {tr(`tasks.due_${c.id}`)}
            </MenuItem>
          ))}
          <MenuItem onSelect={onPickDate}>{tr('tasks.due_pick')}</MenuItem>
          {item.due ? (
            <>
              <MenuSeparator />
              <MenuItem onSelect={() => onChange({ due: '' })}>{tr('tasks.due_clear')}</MenuItem>
            </>
          ) : null}
        </MenuSubContent>
      </MenuSub>
      {projects.length || project ? (
        <MenuSub>
          <MenuSubTrigger>{tr('tasks.project')}</MenuSubTrigger>
          <MenuSubContent>
            <ProjectItems value={project} projects={projects} onPick={(p) => onChange({ project: p })} />
          </MenuSubContent>
        </MenuSub>
      ) : null}
    </>
  )
}

/** ⋯ 메뉴의 「날짜 고르기」 */
export function DueDialog({ value, onClose, onPick }: { value: string | null; onClose: () => void; onPick: (date: string) => void }) {
  const tr = useT()
  const [date, setDate] = React.useState(value ?? localDay())
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        width="sm"
        title={tr('tasks.due_pick')}
        closeLabel={tr('common.close')}
        footer={
          <>
            <Button onClick={onClose}>{tr('common.cancel')}</Button>
            <Button
              variant="primary"
              disabled={!date}
              onClick={() => {
                onPick(date)
                onClose()
              }}
            >
              {tr('common.save')}
            </Button>
          </>
        }
      >
        <Input type="date" autoFocus value={date} aria-label={tr('tasks.due_pick')} onChange={(e) => setDate(e.target.value)} />
      </DialogContent>
    </Dialog>
  )
}
