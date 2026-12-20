// Explorer 폴더 화면의 창: 새 폴더 · 이름 바꾸기 · 종류 · 이모지 · 정보.
import { Button, Dialog, DialogContent, Field, Input, KeyValue, Select } from '@tting-task-manager/ui'
import * as React from 'react'
import { TASK_STATUSES, type FolderRow, type ProjectInfo, type TaskStatus } from '../../api-types'
import { getLang, useT, type MsgKey } from '../../i18n'
import { StatusName } from '../../parts/task'
import { EMOJI, firstGlyph } from './emoji'
import type { Model, Place } from './model'

export type FolderDialog =
  | { kind: 'new'; parent: Place }
  | { kind: 'rename'; folder: FolderRow }
  | { kind: 'rename_project'; folder: FolderRow }
  | { kind: 'kind'; folder: FolderRow }
  | { kind: 'emoji'; folder: FolderRow }
  | { kind: 'info'; folder: FolderRow }

export interface FolderOps {
  create: (parent: Place, kind: string, name: string, emoji: string | null, newKind: string | null) => Promise<unknown>
  rename: (f: FolderRow, name: string) => Promise<unknown>
  renameProject: (f: FolderRow, name: string) => Promise<unknown>
  setKind: (f: FolderRow, kind: string, newKind: string | null) => Promise<unknown>
  setEmoji: (f: FolderRow, emoji: string | null) => Promise<unknown>
}

const NEW_KIND = '__new'
const NAME_MAX = 120
const PRESET_KINDS = ['project', 'epic', 'story', 'sprint', 'milestone', 'folder'] as const

export function kindLabel(m: Model, id: string, t: ReturnType<typeof useT>): string {
  const k = m.kind(id)
  if (k && !k.preset) return k.name ?? id
  return (PRESET_KINDS as readonly string[]).includes(id) ? t(`explorer.kind_${id}` as MsgKey) : id
}

export function FolderDialogs({
  dialog,
  m,
  ops,
  projects,
  onClose,
}: {
  dialog: FolderDialog | null
  m: Model
  ops: FolderOps
  projects: Map<string, ProjectInfo>
  onClose: () => void
}) {
  const t = useT()
  if (!dialog) return null
  const title =
    dialog.kind === 'new'
      ? t('explorer.new_folder')
      : dialog.kind === 'rename'
        ? t('explorer.dialog_rename')
        : dialog.kind === 'rename_project'
          ? t('explorer.dialog_rename_project')
          : dialog.kind === 'kind'
          ? t('explorer.menu_kind')
          : dialog.kind === 'emoji'
            ? t('explorer.dialog_emoji')
            : dialog.folder.name
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent title={title} closeLabel={t('common.close')} width="sm" data-testid={`folder-dialog-${dialog.kind}`}>
        {dialog.kind === 'info' ? (
          <Info f={dialog.folder} m={m} project={dialog.folder.project ? projects.get(dialog.folder.project) : undefined} />
        ) : dialog.kind === 'emoji' ? (
          <EmojiGrid
            onPick={(e) => void ops.setEmoji(dialog.folder, e).then(onClose)}
            onReset={dialog.folder.emoji ? () => void ops.setEmoji(dialog.folder, null).then(onClose) : undefined}
          />
        ) : (
          <FolderForm dialog={dialog} m={m} ops={ops} onClose={onClose} />
        )}
      </DialogContent>
    </Dialog>
  )
}

function EmojiGrid({ onPick, onReset }: { onPick: (e: string) => void; onReset?: () => void }) {
  const t = useT()
  const [typed, setTyped] = React.useState('')
  return (
    <div className="flex flex-col gap-3">
      <div role="listbox" aria-label={t('explorer.field_emoji')} className="grid grid-cols-12 gap-0.5">
        {EMOJI.map((e) => (
          <button key={e} type="button" role="option" aria-selected={false} onClick={() => onPick(e)} className="flex size-7 cursor-default items-center justify-center rounded-md text-heading hover:bg-hover">
            {e}
          </button>
        ))}
      </div>
      <form
        className="flex items-end gap-2"
        onSubmit={(ev) => {
          ev.preventDefault()
          const e = firstGlyph(typed)
          if (e) onPick(e)
        }}
      >
        <Field label={t('explorer.emoji_type')} htmlFor="folder-emoji" className="flex-1">
          <Input id="folder-emoji" size="sm" value={typed} onChange={(e) => setTyped(e.target.value)} />
        </Field>
        <Button type="submit" disabled={!firstGlyph(typed)}>
          {t('common.save')}
        </Button>
      </form>
      {onReset ? (
        <Button variant="ghost" className="self-start" onClick={onReset}>
          {t('explorer.emoji_reset')}
        </Button>
      ) : null}
    </div>
  )
}

function FolderForm({ dialog, m, ops, onClose }: { dialog: Exclude<FolderDialog, { kind: 'emoji' | 'info' }>; m: Model; ops: FolderOps; onClose: () => void }) {
  const t = useT()
  const current = dialog.kind === 'new' ? null : dialog.folder
  const [name, setName] = React.useState(current?.name ?? '')
  const [kind, setKind] = React.useState(current?.kind ?? 'folder')
  const [newKind, setNewKind] = React.useState('')
  const [emoji, setEmoji] = React.useState<string | null>(null)
  const [picking, setPicking] = React.useState(false)
  const [busy, setBusy] = React.useState(false)
  const showName = dialog.kind !== 'kind'
  const showKind = dialog.kind === 'new' || dialog.kind === 'kind'
  const fresh = kind === NEW_KIND ? newKind.trim() : null
  const ready = (!showName || !!name.trim()) && (kind !== NEW_KIND || !!newKind.trim()) && !busy

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!ready) return
    setBusy(true)
    const done =
      dialog.kind === 'new'
        ? await ops.create(dialog.parent, kind, name.trim(), emoji, fresh)
        : dialog.kind === 'rename'
          ? await ops.rename(dialog.folder, name.trim())
          : dialog.kind === 'rename_project'
            ? await ops.renameProject(dialog.folder, name.trim())
            : await ops.setKind(dialog.folder, kind, fresh)
    setBusy(false)
    if (done !== undefined) onClose()
  }

  if (picking) return <EmojiGrid onPick={(e) => (setEmoji(e), setPicking(false))} />
  const shown = emoji ?? (kind === NEW_KIND ? '📁' : (m.kind(kind)?.emoji ?? '📁'))
  return (
    <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-3">
      {showName ? (
        <Field label={t('explorer.field_name')} htmlFor="folder-name">
          <Input id="folder-name" autoFocus value={name} maxLength={NAME_MAX} onChange={(e) => setName(e.target.value)} />
        </Field>
      ) : null}
      {showKind ? (
        <Field label={t('explorer.field_kind')} htmlFor="folder-kind">
          <Select
            id="folder-kind"
            value={kind}
            onValueChange={setKind}
            options={[
              ...m.tree.kinds.filter((k) => k.id !== 'project').map((k) => ({ value: k.id, label: `${k.emoji} ${kindLabel(m, k.id, t)}` })),
              { value: NEW_KIND, label: t('explorer.kind_new') },
            ]}
          />
        </Field>
      ) : null}
      {kind === NEW_KIND ? (
        <Field label={t('explorer.field_kind_name')} htmlFor="folder-kind-name">
          <Input id="folder-kind-name" value={newKind} maxLength={NAME_MAX} onChange={(e) => setNewKind(e.target.value)} />
        </Field>
      ) : null}
      {dialog.kind === 'new' || kind === NEW_KIND ? (
        <Button variant="ghost" className="self-start" onClick={() => setPicking(true)} data-testid="folder-emoji-pick">
          <span aria-hidden>{shown}</span>
          {t('explorer.menu_emoji')}
        </Button>
      ) : null}
      <div className="mt-1 flex justify-end gap-2">
        <Button variant="ghost" onClick={onClose}>
          {t('common.cancel')}
        </Button>
        <Button type="submit" variant="primary" disabled={!ready}>
          {dialog.kind === 'new' ? t('explorer.create') : t('common.save')}
        </Button>
      </div>
    </form>
  )
}

function Info({ f, m, project }: { f: FolderRow; m: Model; project?: ProjectInfo }) {
  const t = useT()
  const counts = m.counts(f.id)
  const total = TASK_STATUSES.reduce((n, s) => n + counts[s], 0)
  return (
    <div className="flex flex-col gap-3" data-info={f.id}>
      <KeyValue
        rows={[
          { k: t('explorer.field_kind'), v: kindLabel(m, f.kind, t) },
          { k: t('explorer.kind_project'), v: f.project ?? t('explorer.info_none') },
          { k: t('explorer.info_created'), v: new Intl.DateTimeFormat(getLang(), { dateStyle: 'medium' }).format(f.created_at) },
          ...(f.kind === 'project' && project
            ? [
                { k: t('explorer.info_work_dir'), v: <span className="font-mono text-meta">{project.work_dir}</span> },
                ...(project.git?.url ? [{ k: t('explorer.project_url'), v: <span className="font-mono text-meta">{project.git.url}</span> }] : []),
                ...(project.error ? [{ k: t('explorer.project_failed'), v: project.error }] : []),
              ]
            : []),
        ]}
      />
      <div className="text-meta text-ink2">{t('explorer.sub_tasks', { n: total })}</div>
      <ul className="flex flex-col gap-1">
        {TASK_STATUSES.map((s: TaskStatus) => (
          <li key={s} className="flex items-center justify-between text-sub">
            <StatusName status={s} />
            <span className="text-ink2 tabular-nums">{counts[s]}</span>
          </li>
        ))}
      </ul>
    </div>
  )
}
