// 「새 프로젝트」 창: 이름과 시작할 것(git 주소 · 이 컴퓨터의 폴더 · 빈 프로젝트). 자료는 workspace 폴더의 project/<이름> 에 둔다.
import { Button, Dialog, DialogContent, Field, Input, Segmented, toast } from '@tting-task-manager/ui'
import { FolderOpen } from 'lucide-react'
import * as React from 'react'
import { inTauri, pickFolder } from '../api'
import { useT } from '../i18n'
import { nameFrom, tildePath } from '../parts/place'
import { useSettings } from '../screens/settings/useSettings'
import { act } from './data'
import { go, peekRoute } from './nav'
import { useWorkspace, useWorkspaces } from './workspace'

type Source = 'git' | 'folder' | 'empty'
const NAME_MAX = 64

export function NewProjectDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  const t = useT()
  const current = useWorkspace()
  const first = useWorkspaces()[0]?.name
  const workspace = current ?? first ?? ''
  const paths = useSettings().data?.paths
  const [name, setName] = React.useState('')
  const [named, setNamed] = React.useState(false)
  const [source, setSource] = React.useState<Source>('git')
  const [url, setUrl] = React.useState('')
  const [branch, setBranch] = React.useState('')
  const [path, setPath] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  React.useEffect(() => {
    if (!open) return
    for (const set of [setName, setUrl, setBranch, setPath]) set('')
    setNamed(false)
    setBusy(false)
  }, [open])

  const from = source === 'git' ? url : source === 'folder' ? path : ''
  const shown = named ? name : nameFrom(from)
  const ready = !!shown.trim() && (source === 'empty' || !!from.trim()) && !busy
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!ready) return
    setBusy(true)
    const made = await act('projects.create', {
      name: shown.trim(),
      source,
      ...(source === 'git' ? { url: url.trim(), ...(branch.trim() ? { branch: branch.trim() } : {}) } : {}),
      ...(source === 'folder' ? { path: path.trim() } : {}),
    })
    setBusy(false)
    if (!made) return
    toast(t(made.state === 'preparing' ? 'explorer.project_created_preparing' : 'explorer.project_created', { name: made.name }), { level: 'ok' })
    onOpenChange(false)
    // Explorer 에서는 새 프로젝트가 보이는 맨 위 폴더로, 다른 화면에서는 그 화면에 남는다
    if (peekRoute().screen === 'explorer') go({ screen: 'explorer' })
  }
  const where = paths ? `${tildePath(paths.workspace, paths.home)}/${workspace}/project/${shown.trim() || '…'}` : ''

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent title={t('explorer.new_project')} closeLabel={t('common.close')} data-testid="new-project-dialog">
        <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-3">
          <Segmented<Source>
            aria-label={t('explorer.project_source')}
            className="self-start"
            value={source}
            onChange={setSource}
            options={[
              { value: 'git', label: t('explorer.source_git') },
              { value: 'folder', label: t('explorer.source_folder') },
              { value: 'empty', label: t('explorer.source_empty') },
            ]}
          />
          {source === 'git' ? (
            <>
              <Field label={t('explorer.project_url')} hint={t('explorer.project_url_hint')} htmlFor="project-url">
                <Input id="project-url" autoFocus value={url} onChange={(e) => setUrl(e.target.value)} spellCheck={false} />
              </Field>
              <Field label={t('explorer.project_branch')} htmlFor="project-branch">
                <Input id="project-branch" value={branch} onChange={(e) => setBranch(e.target.value)} spellCheck={false} />
              </Field>
            </>
          ) : null}
          {source === 'folder' ? (
            <Field label={t('explorer.project_path')} hint={t('explorer.project_folder_hint')} htmlFor="project-path">
              <div className="flex items-center gap-2">
                <Input id="project-path" autoFocus className="flex-1" value={path} onChange={(e) => setPath(e.target.value)} spellCheck={false} />
                {inTauri ? (
                  <Button onClick={() => void pickFolder().then((p) => p && setPath(p))}>
                    <FolderOpen />
                    {t('explorer.project_pick')}
                  </Button>
                ) : null}
              </div>
            </Field>
          ) : null}
          <Field label={t('explorer.field_name')} hint={source === 'empty' ? t('explorer.project_empty_hint') : undefined} htmlFor="project-name">
            <Input
              id="project-name"
              autoFocus={source === 'empty'}
              value={shown}
              maxLength={NAME_MAX}
              onChange={(e) => (setName(e.target.value), setNamed(true))}
            />
          </Field>
          {where ? (
            <p className="text-meta text-ink2" data-testid="project-where">
              {t('explorer.project_where', { path: where })}
            </p>
          ) : null}
          <div className="mt-1 flex justify-end gap-2">
            <Button variant="ghost" onClick={() => onOpenChange(false)}>
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="primary" disabled={!ready}>
              {t('explorer.create')}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  )
}
