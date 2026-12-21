// 「할 일로」 창의 입력칸(메일 · 노트에서 온 제목을 확인하고 만든다): 제목 아래에서 담당자 · 기한 · 프로젝트를 고르고, 비슷한 할 일이 있으면 막지 않는 경고를 보인다.
// 새 할 일은 셸의 떠 있는 입력(shell/FloatInput.tsx)으로 적는다.
import { Button, Input, Kbd } from '@tting-task-manager/ui'
import { Plus } from 'lucide-react'
import * as React from 'react'
import type { Item } from '../../api-types'
import { useT } from '../../i18n'
import { useDuplicates } from '../../parts/duplicate'
import { act } from '../../shell/data'
import { keyText } from '../../shell/hotkey'
import { go, taskRoute } from '../../shell/nav'
import { useWorkspace } from '../../shell/workspace'
import { mentioned, usePeople, withoutMention } from '../../parts/people'
import { AssigneeField, DueField, ProjectField } from '../../parts/task-fields'

/** 입력칸에서 정한 것 */
export interface ComposerDraft {
  title: string
  assignee?: string
  due?: string
  project?: string
}

export function TaskComposer({
  autoFocus = false,
  initialTitle = '',
  initialProject = null,
  create,
  onCreated,
}: {
  autoFocus?: boolean
  /** 메일 · 노트의 「할 일로」가 채워 주는 제목 */
  initialTitle?: string
  /** 처음 골라 둘 프로젝트 (Explorer 의 프로젝트 폴더 안에서 만들 때) */
  initialProject?: string | null
  /** 만드는 길을 바꾼다 (기본은 `app.capture`) */
  create?: (draft: ComposerDraft) => Promise<Item | undefined>
  onCreated?: (item: Item, opened: boolean) => void
}) {
  const t = useT()
  const input = React.useRef<HTMLInputElement>(null)
  const [title, setTitle] = React.useState(initialTitle)
  const [busy, setBusy] = React.useState(false)
  const [assignee, setAssignee] = React.useState<string | null>(null)
  const [due, setDue] = React.useState<string | null>(null)
  const [project, setProject] = React.useState<string | null>(initialProject)
  const workspace = useWorkspace()
  const people = usePeople()
  // 제목의 `@이름` 이 명부의 한 사람만 가리킬 때만 담당자로 권한다
  const hint = assignee ? null : mentioned(title, people)

  const dup = useDuplicates(title, 'mt-2')

  const submit = async (open: boolean) => {
    const q = title.trim()
    if (!q || busy) return
    setBusy(true)
    const draft: ComposerDraft = { title: q, ...(assignee ? { assignee } : {}), ...(due ? { due } : {}), ...(project ? { project } : {}) }
    const item = await (create ? create(draft) : act('app.capture', { kind: 'task', status: 'todo', ...draft }))
    setBusy(false)
    if (!item) return
    setTitle('')
    setAssignee(null)
    setDue(null)
    setProject(initialProject)
    dup.reset()
    onCreated?.(item, open)
    if (open) go(taskRoute(item.ref))
  }

  return (
    <div className="shrink-0">
      <div className="flex items-center gap-2">
        <Input
          ref={input}
          autoFocus={autoFocus}
          data-testid="composer-title"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
              e.preventDefault()
              void submit(e.metaKey || e.ctrlKey)
            }
            if (e.key === 'Escape') setTitle('')
          }}
          placeholder={t('today.composer_placeholder')}
          icon={<Plus />}
          trailing={<Kbd>{keyText('⌘↵')}</Kbd>}
          aria-label={t('today.composer_placeholder')}
        />
        <Button variant="primary" disabled={!title.trim() || busy} onClick={() => void submit(false)}>
          {t('today.composer_add')}
        </Button>
      </div>
      <div data-task-fields className="mt-1 -ml-1.5 flex flex-wrap items-center gap-y-1">
        <AssigneeField value={assignee} onChange={setAssignee} />
        <DueField value={due} onChange={(d) => setDue(d || null)} />
        <ProjectField value={project} workspace={workspace} onChange={(p) => setProject(p || null)} />
        {hint ? (
          <Button
            size="sm"
            variant="accent"
            className="ml-1.5"
            data-testid="mention-suggest"
            onClick={() => {
              setAssignee(hint.who.handle)
              setTitle(withoutMention(title, hint.token))
              input.current?.focus()
            }}
          >
            {t('tasks.mention_suggest', { name: hint.who.name })}
          </Button>
        ) : null}
      </div>
      <div className="mt-1 text-meta text-ink2">{t('today.composer_hint')}</div>
      {dup.banner}
    </div>
  )
}
