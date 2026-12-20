// workspace 이름을 받는 창: 새로 만들거나 이름을 바꾼다. 이름은 ~/.tting/workspace/<이름> 폴더가 된다.
import { Button, Dialog, DialogContent, Field, Input, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import { useT } from '../i18n'
import { tildePath } from '../parts/place'
import { useSettings } from '../screens/settings/useSettings'
import { act } from './data'
import { setWorkspace, useWorkspace } from './workspace'

const NAME_MAX = 64

/** `rename` 을 주면 그 workspace 의 이름을 바꾸고, 없으면 새로 만든다 */
export function WorkspaceDialog({ open, rename, onOpenChange, onDone }: { open: boolean; rename?: string; onOpenChange: (o: boolean) => void; onDone?: () => void }) {
  const t = useT()
  const current = useWorkspace()
  const paths = useSettings().data?.paths
  const [name, setName] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  React.useEffect(() => {
    if (open) (setName(rename ?? ''), setBusy(false))
  }, [open, rename])

  const next = name.trim()
  const ready = !!next && next !== rename && !busy
  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!ready) return
    setBusy(true)
    const ok = rename ? await act('workspaces.rename', { name: rename, to: next }) : await act('workspaces.create', { name: next })
    setBusy(false)
    if (!ok) return
    // 만든 workspace 로, 이름을 바꾼 것이 지금 workspace 면 새 이름으로 옮긴다
    if (!rename || current === rename || current === null) setWorkspace(ok.name)
    toast(t(rename ? 'settings.workspace.renamed' : 'settings.workspace.created', { name: ok.name }), { level: 'ok' })
    onOpenChange(false)
    onDone?.()
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent title={t(rename ? 'settings.workspace.rename_title' : 'settings.workspace.new')} closeLabel={t('common.close')} width="sm" data-testid="workspace-dialog">
        <form onSubmit={(e) => void submit(e)} className="flex flex-col gap-3">
          <Field
            label={t('settings.workspace.name')}
            hint={rename ? t('settings.workspace.rename_hint') : t('settings.workspace.new_hint')}
            htmlFor="workspace-name"
          >
            <Input id="workspace-name" autoFocus value={name} maxLength={NAME_MAX} onChange={(e) => setName(e.target.value)} />
          </Field>
          {paths ? (
            <p className="text-meta text-ink2" data-testid="workspace-where">
              {t('explorer.project_where', { path: `${tildePath(paths.workspace, paths.home)}/${next || '…'}` })}
            </p>
          ) : null}
          <div className="mt-1 flex justify-end gap-2">
            <Button variant="ghost" onClick={() => onOpenChange(false)}>
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="primary" disabled={!ready}>
              {rename ? t('common.save') : t('explorer.create')}
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  )
}
