// 설정 → workspace: 목록 · 만들기 · 이름 바꾸기 · 지우기(비어 있을 때만).
import { AlertDialog, Badge, Button, ErrorLine, IconButton, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, SkeletonList, toast } from '@tting-task-manager/ui'
import { FolderOpen, MoreHorizontal, Plus } from 'lucide-react'
import * as React from 'react'
import { revealPath } from '../../api'
import type { WorkspaceInfo } from '../../api-types'
import { useT } from '../../i18n'
import { tildePath } from '../../parts/place'
import { act, useLatest } from '../../shell/data'
import { setWorkspace, useWorkspace } from '../../shell/workspace'
import { WorkspaceDialog } from '../../shell/WorkspaceDialog'
import { SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSettings } from './useSettings'

export function WorkspacePage() {
  const t = useT()
  const list = useLatest('workspaces.info', {}, { scopes: ['settings', 'tasks', 'projects', 'chat'] })
  const home = useSettings().data?.paths.home
  const current = useWorkspace() ?? list.data?.default ?? null
  const [dialog, setDialog] = React.useState<{ rename?: string } | null>(null)
  const [del, setDel] = React.useState<WorkspaceInfo | null>(null)

  const remove = async (w: WorkspaceInfo) => {
    const ok = await act('workspaces.delete', { name: w.name })
    if (!ok) return
    const rest = list.data?.items.find((x) => x.name !== w.name)
    if (current === w.name && rest) setWorkspace(rest.name)
    toast(t('settings.workspace.deleted', { name: w.name }), { level: 'ok' })
    list.reload()
  }

  return (
    <SettingsPage title={t('settings.menu.workspace')} description={t('settings.menu_desc.workspace')}>
      <SettingsSection
        description={t('settings.workspace.hint')}
        actions={
          <Button size="sm" variant="primary" onClick={() => setDialog({})} data-testid="workspace-new">
            <Plus />
            {t('settings.workspace.new')}
          </Button>
        }
      >
        {list.error && !list.data ? (
          <SettingsBlock>
            <ErrorLine onRetry={list.reload} retryLabel={t('common.retry')}>
              {list.error}
            </ErrorLine>
          </SettingsBlock>
        ) : !list.data ? (
          <SettingsBlock>
            <SkeletonList />
          </SettingsBlock>
        ) : (
          list.data.items.map((w) => (
            <SettingsRow
              key={w.name}
              label={
                <span className="flex items-center gap-2" data-workspace={w.name}>
                  <span className="font-medium">{w.name}</span>
                  {current === w.name ? <Badge tone="accent">{t('settings.workspace.current')}</Badge> : null}
                  {w.live_runs ? <Badge tone="neutral">{t('settings.workspace.running', { n: w.live_runs })}</Badge> : null}
                </span>
              }
              hint={
                <>
                  <span className="block">{t('settings.workspace.counts', { tasks: w.tasks, projects: w.projects, chats: w.chats })}</span>
                  <span className="block truncate font-mono">{tildePath(w.path, home)}</span>
                </>
              }
            >
              <IconButton label={t('settings.vault_open')} onClick={() => void revealPath(w.path)}>
                <FolderOpen />
              </IconButton>
              <Menu>
                <MenuTrigger asChild>
                  <IconButton label={t('common.menu')} noTooltip data-testid={`workspace-menu-${w.name}`}>
                    <MoreHorizontal />
                  </IconButton>
                </MenuTrigger>
                <MenuContent>
                  <MenuItem disabled={current === w.name} onSelect={() => setWorkspace(w.name)}>
                    {t('settings.workspace.use')}
                  </MenuItem>
                  <MenuItem disabled={w.live_runs > 0} onSelect={() => setDialog({ rename: w.name })}>
                    {t('explorer.menu_rename')}
                  </MenuItem>
                  <MenuSeparator />
                  <MenuItem danger disabled={!w.empty} onSelect={() => setDel(w)}>
                    {t('common.delete')}
                  </MenuItem>
                </MenuContent>
              </Menu>
            </SettingsRow>
          ))
        )}
      </SettingsSection>
      <p className="text-meta text-ink2">{t('settings.workspace.delete_rule')}</p>
      <WorkspaceDialog open={!!dialog} rename={dialog?.rename} onOpenChange={(o) => !o && setDialog(null)} onDone={list.reload} />
      <AlertDialog
        open={!!del}
        onOpenChange={(o) => !o && setDel(null)}
        title={t('settings.workspace.delete_title', { name: del?.name ?? '' })}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => del && void remove(del)}
      />
    </SettingsPage>
  )
}
