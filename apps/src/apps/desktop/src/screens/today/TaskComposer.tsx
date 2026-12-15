// 할 일 입력칸(오늘 화면 맨 위 · 「새 할 일」 창): 제목 아래에서 담당자 · 기한 · 프로젝트를 고르고, 제목을 멈추면 중복 검사 → 막지 않는 경고 배너.
// 모호 구간이면 판정 모델 토너먼트(knowledge.judge_duplicate)를 따로 불러 배너를 고친다.
import { Banner, Button, Input, Kbd } from '@tting-os/ui'
import { Plus } from 'lucide-react'
import * as React from 'react'
import { call, withTimeout } from '../../api'
import type { DuplicateCheck, DuplicateVerdict, Item, JudgedDuplicate } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { useCommand } from '../../shell/actions'
import { act } from '../../shell/data'
import { useDebounced } from '../../shell/debounce'
import { go, taskRoute } from '../../shell/nav'
import { useWorkspace } from '../../shell/workspace'
import { mentioned, usePeople, withoutMention } from '../../parts/people'
import { statusLabel } from '../../parts/task'
import { AssigneeField, DueField, ProjectField } from '../../parts/task-fields'

const CHECK_DELAY_MS = 400
const CHECK_TIMEOUT_MS = 1500
const JUDGE_TIMEOUT_MS = 25_000
const MIN_TITLE = 4
const DUP_TITLE: Record<Exclude<DuplicateVerdict, 'new'>, MsgKey> = {
  duplicate: 'today.dup_duplicate',
  follow_up: 'today.dup_follow_up',
  ambiguous: 'today.dup_ambiguous',
  subtask: 'today.dup_subtask',
}

/** 입력칸에서 정한 것 */
export interface ComposerDraft {
  title: string
  assignee?: string
  due?: string
  project?: string
}

export function TaskComposer({
  dialog = false,
  autoFocus = false,
  initialTitle = '',
  initialProject = null,
  create,
  onCreated,
}: {
  /** 「새 할 일」 창 안: 명령 `new_task` 는 오늘 화면의 입력칸만 받는다 */
  dialog?: boolean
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
  useCommand('new_task', () => input.current?.focus(), !dialog)
  const [title, setTitle] = React.useState(initialTitle)
  const [dup, setDup] = React.useState<DuplicateCheck | null>(null)
  const [judged, setJudged] = React.useState<{ title: string; r: JudgedDuplicate } | null>(null)
  const [judging, setJudging] = React.useState(false)
  const [ignored, setIgnored] = React.useState<string | null>(null)
  const [busy, setBusy] = React.useState(false)
  const [assignee, setAssignee] = React.useState<string | null>(null)
  const [due, setDue] = React.useState<string | null>(null)
  const [project, setProject] = React.useState<string | null>(initialProject)
  const workspace = useWorkspace()
  const people = usePeople()
  // 제목의 `@이름` 이 명부의 한 사람만 가리킬 때만 담당자로 권한다
  const hint = assignee ? null : mentioned(title, people)

  const settled = useDebounced(title.trim(), CHECK_DELAY_MS)
  React.useEffect(() => {
    const q = settled
    if (q.length < MIN_TITLE) {
      setDup(null)
      return
    }
    let live = true
    withTimeout(call('knowledge.check_duplicate', { title: q }), CHECK_TIMEOUT_MS).then(
      (r) => {
        if (!live) return
        setDup(r)
        setJudged(null)
        if (!r.needsLlmJudge || !r.matches.length) return
        // 모호 구간: 판정 모델 토너먼트 (기다리는 동안 배너는 그대로)
        setJudging(true)
        withTimeout(call('knowledge.judge_duplicate', { title: q }), JUDGE_TIMEOUT_MS)
          .then((j) => live && j.judged && setJudged({ title: q, r: j }), () => {})
          .finally(() => live && setJudging(false))
      },
      () => live && setDup(null), // 중복 검사는 막지 않는 경고라 실패하면 배너만 내린다
    )
    return () => {
      live = false
      setJudging(false)
    }
  }, [settled])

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
    setDup(null)
    setJudged(null)
    setIgnored(null)
    onCreated?.(item, open)
    if (open) go(taskRoute(item.ref))
  }

  // 토너먼트 결과가 같은 제목이면 그것으로 배너를 고친다 (new 면 배너를 내린다)
  const j = judged && judged.title === title.trim() ? judged.r : null
  const verdict = j ? j.verdict : dup?.verdict
  const matches = j ? (j.champion ? [j.champion, ...j.matches.filter((m) => m.ref !== j.champion!.ref)] : []) : (dup?.matches ?? [])
  const show = dup && verdict && verdict !== 'new' && matches.length > 0 && ignored !== title.trim()
  return (
    <div className="shrink-0">
      <div data-tour="today-composer" className="flex items-center gap-2">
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
          trailing={<Kbd>⌘↵</Kbd>}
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
      {show ? (
        <Banner
          tone="warn"
          className="mt-2"
          title={t(DUP_TITLE[verdict])}
          actions={
            <Button size="sm" variant="ghost" onClick={() => setIgnored(title.trim())}>
              {t('today.dup_ignore')}
            </Button>
          }
        >
          {judging && !j ? (
            <div className="text-meta text-ink2" data-testid="dup-judging">
              {t('today.dup_judging')}
            </div>
          ) : null}
          {j?.reason ? (
            <div className="text-meta text-ink2" data-testid="dup-judged">
              {t('today.dup_judged', { reason: j.reason })}
            </div>
          ) : null}
          <ul className="mt-1 flex flex-col gap-0.5">
            {matches.map((m) => (
              <li key={m.ref}>
                <button
                  type="button"
                  onClick={() => go(taskRoute(m.ref))}
                  className="cursor-default text-left text-sub text-ink underline decoration-accent underline-offset-4 hover:decoration-2"
                >
                  {m.title}
                </button>
                <span className="ml-2 text-meta text-ink2">
                  {statusLabel(m.status)} · {Math.round(m.score * 100)}%
                </span>
              </li>
            ))}
          </ul>
        </Banner>
      ) : null}
    </div>
  )
}
