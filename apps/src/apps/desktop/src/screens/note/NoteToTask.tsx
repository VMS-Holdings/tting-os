// 노트 페이지의 「할 일로」: 페이지 전체 또는 고른 줄로 할 일을 만든다. 줄이 여럿이면 줄마다 하나씩 만들지 묻는다.
import { Button, Checkbox, Dialog, DialogContent, Field, Input, Segmented } from '@tting-task-manager/ui'
import * as React from 'react'
import type { Item, TaskDraft } from '../../api-types'
import { useT } from '../../i18n'
import { AssigneeField, DueField, ProjectField } from '../../parts/task-fields'
import { toTask } from '../../parts/to-task'
import { useWorkspace } from '../../shell/workspace'
import { asBody } from './to-task'

type Mode = 'each' | 'one'

export function NoteToTask({ path, pageTitle, lines, picked, onClose, onDone }: { path: string; pageTitle: string; lines: string[]; picked: boolean; onClose: () => void; onDone: (items: Item[]) => void }) {
  const t = useT()
  const workspace = useWorkspace()
  const many = lines.length > 1
  const [mode, setMode] = React.useState<Mode>(many ? 'each' : 'one')
  const [off, setOff] = React.useState<Set<number>>(new Set())
  // 한 줄을 골랐으면 그 줄이 제목, 여러 줄을 골랐으면 첫 줄이 제목, 고르지 않았으면 페이지 제목
  const [title, setTitle] = React.useState(picked || lines.length === 1 ? (lines[0] ?? pageTitle) : pageTitle)
  const [assignee, setAssignee] = React.useState<string | null>(null)
  const [due, setDue] = React.useState<string | null>(null)
  const [project, setProject] = React.useState<string | null>(null)
  const [busy, setBusy] = React.useState(false)

  const chosen = lines.filter((_, i) => !off.has(i))
  const count = mode === 'each' ? chosen.length : 1
  const valid = mode === 'each' ? chosen.length > 0 : !!title.trim()
  const shared = { ...(assignee ? { assignee } : {}), ...(due ? { due } : {}), ...(project ? { project } : {}) }

  const submit = async () => {
    if (!valid || busy) return
    const rest = picked ? lines.slice(1) : lines
    const drafts: TaskDraft[] = mode === 'each' ? chosen.map((l) => ({ title: l, ...shared })) : [{ title: title.trim(), ...(many ? { body: asBody(rest) } : {}), ...shared }]
    setBusy(true)
    const made = await toTask({ kind: 'note', path }, drafts)
    setBusy(false)
    if (!made) return
    onDone(made)
    onClose()
  }

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={t('tasks.to_task')}
        description={t('note.to_task_from', { title: pageTitle })}
        closeLabel={t('common.close')}
        data-testid="note-to-task"
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!valid || busy} onClick={() => void submit()} data-testid="note-to-task-make">
              {t('note.to_task_make', { n: count })}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          {many ? (
            <Segmented<Mode>
              className="self-start"
              aria-label={t('note.to_task_how')}
              value={mode}
              onChange={setMode}
              options={[
                { value: 'each', label: t('note.to_task_each', { n: lines.length }) },
                { value: 'one', label: t('note.to_task_one') },
              ]}
            />
          ) : null}
          {mode === 'each' ? (
            <ul className="flex max-h-scroll-sm flex-col overflow-y-auto rounded-md border border-line p-1">
              {lines.map((l, i) => (
                <li key={`${i}:${l}`}>
                  <label className="flex min-h-8 cursor-default items-center gap-2 rounded-md px-2 py-1 text-sub text-ink hover:bg-hover">
                    <Checkbox
                      checked={!off.has(i)}
                      onCheckedChange={(on) =>
                        setOff((s) => {
                          const n = new Set(s)
                          if (on) n.delete(i)
                          else n.add(i)
                          return n
                        })
                      }
                    />
                    <span className="min-w-0 flex-1 truncate">{l}</span>
                  </label>
                </li>
              ))}
            </ul>
          ) : (
            <Field label={t('chat.field_title')} htmlFor="note-task-title">
              <Input
                id="note-task-title"
                autoFocus
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                onKeyDown={(e) => e.key === 'Enter' && !e.nativeEvent.isComposing && void submit()}
              />
            </Field>
          )}
          <div data-task-fields className="-ml-1.5 flex flex-wrap items-center">
            <AssigneeField value={assignee} onChange={setAssignee} />
            <DueField value={due} onChange={(d) => setDue(d || null)} />
            <ProjectField value={project} workspace={workspace} onChange={(p) => setProject(p || null)} />
          </div>
        </div>
      </DialogContent>
    </Dialog>
  )
}
