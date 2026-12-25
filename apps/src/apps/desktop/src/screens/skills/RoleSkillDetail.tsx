// 역할 스킬 상세: 쓰는 역할과, 폴더 안의 글을 고치는 칸. 저장하지 않은 글은 화면을 오가도 남는다.
import { AlertDialog, Badge, Banner, Button, ErrorLine, Field, FilterChip, IconButton, Input, Section, SkeletonList, Textarea, toast, cn } from '@tting-task-manager/ui'
import { FolderOpen, Plus, RotateCcw, Trash2 } from 'lucide-react'
import * as React from 'react'
import type { RoleSkillDetail as Detail, RoleSkillFile } from '../../api-types'
import { useT } from '../../i18n'
import { roleLabel, skillAbout } from '../../parts/roles'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { approxTokens, formatBytes } from './format'
import { hubRoute } from './model'
import { DetailFrame } from './parts'

const SKILL_FILE = 'SKILL.md'
const COPIES = '~/.tting/skills/role-skills'
const PUT_AWAY = '~/.tting/skill-library/.removed/role-skills'

/** `was` 는 고치기 시작할 때 파일에 있던 글. 그사이 밖에서 바뀌면 저장하지 않는다 */
type Draft = { was: string; text: string }

const drafts = new Map<string, Draft>()
const draftId = (name: string, path: string) => `${name}/${path}`

export function RoleSkillDetail({ name }: { name: string }) {
  const t = useT()
  const q = useLatest('role_skills.get', { name }, { scopes: ['skills', 'settings'] })
  return (
    <DetailFrame tab="skills">
      {q.error && !q.data ? (
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      ) : q.data ? (
        <Loaded s={q.data} onSaved={q.set} />
      ) : (
        <SkeletonList rows={6} />
      )}
    </DetailFrame>
  )
}

function Loaded({ s, onSaved }: { s: Detail; onSaved: (next: Detail) => void }) {
  const t = useT()
  const [picked, setPicked] = React.useState(SKILL_FILE)
  const [asking, setAsking] = React.useState(false)
  const [restored, setRestored] = React.useState(0)
  const file = s.files.find((f) => f.path === picked) ?? s.files.find((f) => f.path === SKILL_FILE)
  const names = { skill: s.name, path: PUT_AWAY }

  const forget = () => s.files.forEach((f) => drafts.delete(draftId(s.name, f.path)))
  const restore = async () => {
    const next = await act('role_skills.reset', { name: s.name })
    if (!next) return
    forget()
    setRestored((n) => n + 1)
    onSaved(next)
    toast(t('roles.restore_done', names), { level: 'ok' })
  }
  const remove = async () => {
    if (!(await act('role_skills.delete', { name: s.name }))) return
    forget()
    toast(t('roles.removed', names), { level: 'ok' })
    go(hubRoute('skills'))
  }

  return (
    <>
      <div className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5">
            <h2 className="mr-1 text-title font-semibold text-ink">{s.name}</h2>
            {s.custom || s.edited ? <Badge tone="accent">{t(s.custom ? 'roles.mine' : 'work.skill_edited')}</Badge> : null}
            <span className="text-meta text-ink2 tabular-nums">{`${t('skillhub.col_tokens')} ${approxTokens(s.tokens)}`}</span>
          </div>
          <p className="mt-1 text-sub text-ink2">{skillAbout(s)}</p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
          <Button onClick={() => void act('role_skills.reveal', { name: s.name })}>
            <FolderOpen />
            {t('skillhub.open_folder')}
          </Button>
          {s.custom ? (
            <Button onClick={() => setAsking(true)} data-testid="role-skill-delete">
              <Trash2 />
              {t('roles.remove')}
            </Button>
          ) : s.edited ? (
            <Button onClick={() => setAsking(true)} data-testid="role-skill-reset">
              <RotateCcw />
              {t('work.skill_reset')}
            </Button>
          ) : null}
        </div>
      </div>

      <UsedBy name={s.name} />

      <Section title={t('roles.files')} count={s.files.length} actions={<NewFile s={s} onAdded={(next, path) => (onSaved(next), setPicked(path))} />}>
        <div className="mt-1 flex min-h-0 items-start gap-4">
          <ul data-testid="role-skill-files" className="max-h-pane-xl w-60 shrink-0 divide-y divide-line overflow-auto rounded-lg border border-line bg-panel">
            {[...s.files].sort((a, b) => Number(b.path === SKILL_FILE) - Number(a.path === SKILL_FILE)).map((f) => (
              <li key={f.path}>
                <button
                  type="button"
                  aria-current={f === file || undefined}
                  title={f.path}
                  onClick={() => setPicked(f.path)}
                  className={cn('flex w-full cursor-default items-center gap-2 px-3 py-1.5 text-left hover:bg-hover focus-visible:-outline-offset-2', f === file && 'bg-selected')}
                >
                  <span className="min-w-0 flex-1 truncate font-mono text-meta text-ink">{f.path}</span>
                  {f.edited ? <Badge tone="accent">{t('work.skill_edited')}</Badge> : <span className="shrink-0 text-min text-ink2 tabular-nums">{formatBytes(f.bytes)}</span>}
                </button>
              </li>
            ))}
          </ul>
          {file ? <FileEditor key={`${restored}:${draftId(s.name, file.path)}`} name={s.name} file={file} onSaved={onSaved} /> : null}
        </div>
        {s.custom ? null : <p className="mt-2 text-meta text-ink2">{t('roles.kept_at', { path: `${COPIES}/${s.name}` })}</p>}
      </Section>

      <AlertDialog
        open={asking}
        onOpenChange={setAsking}
        title={t(s.custom ? 'roles.remove_title' : 'roles.restore_title', names)}
        description={t(s.custom ? 'roles.remove_body' : 'roles.restore_body', names)}
        confirmLabel={t(s.custom ? 'common.delete' : 'work.skill_reset')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void (s.custom ? remove() : restore())}
      />
    </>
  )
}

function UsedBy({ name }: { name: string }) {
  const t = useT()
  const q = useLatest('agents.work', {}, { scopes: ['settings', 'agents', 'skills'] })
  const roles = q.data?.roles ?? []
  const toggle = async (role: string) => {
    const m = roles.find((r) => r.name === role)?.skills.find((x) => x.name === name)
    const next = await act('agents.save_role', { name: role, skills: { [name]: !m?.on ? true : m.default ? false : null } })
    if (next) q.set(next)
  }
  return (
    <Section title={t('roles.used_by')}>
      <div className="flex flex-wrap gap-1.5" role="group" aria-label={t('roles.used_by')} data-testid="role-skill-roles">
        {roles.map((r) => (
          <FilterChip key={r.name} active={r.skills.some((m) => m.name === name && m.on)} onClick={() => void toggle(r.name)}>
            {roleLabel(r.name, roles)}
          </FilterChip>
        ))}
      </div>
      <p className="mt-2 text-meta text-ink2">{t('roles.used_by_hint')}</p>
    </Section>
  )
}

function NewFile({ s, onAdded }: { s: Detail; onAdded: (next: Detail, path: string) => void }) {
  const t = useT()
  const [path, setPath] = React.useState<string | null>(null)
  if (path === null)
    return (
      <Button size="sm" onClick={() => setPath('')} data-testid="role-skill-add-file">
        <Plus />
        {t('roles.file_add')}
      </Button>
    )
  const taken = s.files.some((f) => f.path.toLowerCase() === path.toLowerCase())
  const add = async (e: React.FormEvent) => {
    e.preventDefault()
    const next = await act('role_skills.save', { name: s.name, path, text: '' })
    if (!next) return
    setPath(null)
    onAdded(next, path)
  }
  return (
    <form onSubmit={(e) => void add(e)} className="flex items-start gap-2">
      <Field label={<span className="sr-only">{t('roles.file_path')}</span>} htmlFor="role-skill-path" error={taken ? t('roles.file_exists') : undefined}>
        <Input id="role-skill-path" size="sm" autoFocus className="w-72 font-mono" value={path} onChange={(e) => setPath(e.target.value.trim())} placeholder={t('roles.file_path_hint')} spellCheck={false} />
      </Field>
      <Button size="sm" type="submit" disabled={!path || taken}>
        {t('common.add')}
      </Button>
      <Button size="sm" variant="ghost" onClick={() => setPath(null)}>
        {t('common.cancel')}
      </Button>
    </form>
  )
}

function FileEditor({ name, file, onSaved }: { name: string; file: RoleSkillFile; onSaved: (next: Detail) => void }) {
  const t = useT()
  const id = draftId(name, file.path)
  const q = useLatest('role_skills.read', { name, path: file.path }, { scopes: ['skills'], skip: !file.text })
  const [draft, setDraft] = React.useState(() => drafts.get(id))
  const [busy, setBusy] = React.useState(false)
  const [deleting, setDeleting] = React.useState(false)
  const discard = () => {
    drafts.delete(id)
    setDraft(undefined)
  }
  const keep = (next: Draft) => {
    drafts.set(id, next)
    setDraft(next)
  }
  const type = (now: string, text: string) => {
    if (text === now) discard()
    else keep({ was: draft?.was ?? now, text })
  }
  const save = async ({ was, text }: Draft, done: string) => {
    const sent = drafts.get(id)
    setBusy(true)
    const next = await act('role_skills.save', { name, path: file.path, text, was })
    setBusy(false)
    if (!next) return q.reload()
    q.set((d) => d && { ...d, text })
    // 저장하는 동안 더 친 글은 저장한 글 위에 남긴다
    const typed = drafts.get(id)
    if (typed && typed !== sent) keep({ was: text, text: typed.text })
    else discard()
    onSaved(next)
    toast(done, { level: 'ok' })
  }
  const remove = async () => {
    const next = await act('role_skills.delete_file', { name, path: file.path })
    if (!next) return
    drafts.delete(id)
    onSaved(next)
    toast(t('roles.file_deleted', { path: file.path }), { level: 'ok' })
  }
  const original = q.data?.original ?? null
  return (
    <div className="flex min-w-0 flex-1 flex-col gap-2" data-testid="role-skill-editor">
      <div className="flex min-h-7 items-center gap-2">
        <span className="min-w-0 flex-1 truncate font-mono text-meta text-ink" title={file.path}>
          {file.path}
        </span>
        {draft ? (
          <>
            <span className="text-meta text-ink2">{t('work.skill_changed')}</span>
            <Button size="sm" variant="ghost" disabled={busy} onClick={discard}>
              {t('roles.file_discard')}
            </Button>
          </>
        ) : null}
        {q.data && file.edited && original !== null ? (
          <Button size="sm" variant="ghost" disabled={busy} onClick={() => q.data && void save({ was: q.data.text, text: original }, t('roles.file_restored', { path: file.path }))}>
            <RotateCcw />
            {t('roles.file_restore')}
          </Button>
        ) : null}
        {file.path === SKILL_FILE ? null : (
          <IconButton size="sm" label={t('roles.file_delete')} onClick={() => setDeleting(true)}>
            <Trash2 />
          </IconButton>
        )}
        {file.text ? (
          <Button size="sm" variant="primary" disabled={busy || !draft} onClick={() => draft && void save(draft, t('roles.file_saved', { path: file.path }))}>
            {t('common.save')}
          </Button>
        ) : null}
      </div>
      {!file.text ? (
        <Banner tone="info">{t('roles.file_not_text')}</Banner>
      ) : q.error && !q.data ? (
        <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
          {q.error}
        </ErrorLine>
      ) : !q.data ? (
        <SkeletonList rows={8} />
      ) : (
        <Textarea rows={26} className="font-mono text-meta" value={draft?.text ?? q.data.text} onChange={(e) => q.data && type(q.data.text, e.target.value)} aria-label={file.path} spellCheck={false} />
      )}
      <AlertDialog
        open={deleting}
        onOpenChange={setDeleting}
        title={t('roles.file_delete')}
        description={t('roles.file_delete_body', { path: file.path })}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => void remove()}
      />
    </div>
  )
}
