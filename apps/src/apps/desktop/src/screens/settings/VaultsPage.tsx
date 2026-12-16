import {
  AlertDialog,
  Badge,
  Button,
  Dialog,
  DialogContent,
  Dot,
  EmptyState,
  ErrorLine,
  Field,
  IconButton,
  Input,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  SkeletonList,
  toast,
} from '@tting-os/ui'
import { Archive, FolderOpen, MoreHorizontal, Plus, RefreshCw, X } from 'lucide-react'
import * as React from 'react'
import { revealPath } from '../../api'
import type { Vault } from '../../api-types'
import { useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

const NAME_EXAMPLE = 'work'

export function VaultsPage() {
  const t = useT()
  const vaults = useLatest('vault.list', {}, { scopes: ['vaults'] })
  const [edit, setEdit] = React.useState<Partial<Vault> | null>(null)
  const [del, setDel] = React.useState<Vault | null>(null)

  return (
    <SettingsPage title={t('settings.menu.vaults')} description={t('settings.menu_desc.vaults')}>
      <SettingsSection
        description={t('settings.vaults_hint')}
        actions={
          <>
            <Button size="sm" onClick={vaults.reload} variant="ghost">
              <RefreshCw />
              {t('common.refresh')}
            </Button>
            <Button size="sm" variant="primary" onClick={() => setEdit({})}>
              <Plus />
              {t('settings.vault_add')}
            </Button>
          </>
        }
      >
        {vaults.error && !vaults.data ? (
          <SettingsBlock>
            <ErrorLine onRetry={vaults.reload} retryLabel={t('common.retry')}>
              {vaults.error}
            </ErrorLine>
          </SettingsBlock>
        ) : !vaults.data ? (
          <SettingsBlock>
            <SkeletonList />
          </SettingsBlock>
        ) : vaults.data.items.length === 0 ? (
          <EmptyState compact icon={<Archive />} title={t('settings.vault_empty')} />
        ) : (
          vaults.data.items.map((v) => (
            <SettingsRow
              key={v.name}
              leading={<Dot tone="ok" />}
              label={
                <span className="flex items-center gap-2">
                  <span className="font-medium">{v.title}</span>
                  <span className="font-mono text-meta text-ink2">{v.name}</span>
                  {v.default ? <Badge tone="accent">{t('settings.vault_default')}</Badge> : null}
                </span>
              }
              hint={<span className="block truncate font-mono">{v.path}</span>}
            >
              <IconButton label={t('settings.vault_open')} onClick={() => void revealPath(v.path)}>
                <FolderOpen />
              </IconButton>
              <Menu>
                <MenuTrigger asChild>
                  <IconButton label={t('common.menu')} noTooltip>
                    <MoreHorizontal />
                  </IconButton>
                </MenuTrigger>
                <MenuContent>
                  <MenuItem onSelect={() => setEdit(v)}>{t('common.edit')}</MenuItem>
                  <MenuItem disabled={v.default} onSelect={() => void act('vault.set_default', { name: v.name }).then(vaults.reload)}>
                    {t('settings.vault_make_default')}
                  </MenuItem>
                  <MenuItem
                    onSelect={() =>
                      void act('vault.check', { name: v.name }).then((r) => r !== undefined && toast(t('settings.vault_checked', { name: v.title }), { level: 'ok' }))
                    }
                  >
                    {t('settings.vault_check')}
                  </MenuItem>
                  <MenuSeparator />
                  <MenuItem danger disabled={v.default} onSelect={() => setDel(v)}>
                    {t('common.delete')}
                  </MenuItem>
                </MenuContent>
              </Menu>
            </SettingsRow>
          ))
        )}
      </SettingsSection>
      <SettingsSection>
        <SkipIssuesRow />
      </SettingsSection>
      {edit ? <VaultDialog initial={edit} onClose={() => setEdit(null)} onSaved={vaults.reload} /> : null}
      <AlertDialog
        open={!!del}
        onOpenChange={(o) => !o && setDel(null)}
        title={t('settings.vault_delete_title', { name: del?.title ?? '' })}
        description={t('settings.vault_delete_body')}
        confirmLabel={t('common.delete')}
        cancelLabel={t('common.cancel')}
        danger
        onConfirm={() => del && void act('vault.delete', { name: del.name }).then(vaults.reload)}
      />
    </SettingsPage>
  )
}

/** 지식을 뽑지 않을 이슈: 제목 · 프로젝트 · 저장소 이름에 든 말로 고른다 */
function SkipIssuesRow() {
  const t = useT()
  const { data, busy, set } = useSetter()
  const [word, setWord] = React.useState('')
  const words = data?.knowledge.skip_issues ?? []
  const save = (next: string[]) => set('knowledge.skip_issues', next)
  const add = async (e: React.FormEvent) => {
    e.preventDefault()
    if (word.trim() && (await save([...words, word]))) setWord('')
  }
  return (
    <SettingsRow
      data-testid="skip-issues"
      htmlFor="skip-issue"
      label={t('settings.skip_issues')}
      hint={t('settings.skip_issues_hint')}
      below={
        <div className="flex flex-col gap-2">
          {words.length ? (
            <ul className="flex flex-wrap gap-1.5">
              {words.map((w) => (
                <li key={w} className="flex h-7 min-w-0 items-center gap-0.5 rounded-sm border border-line pl-2.5 text-meta text-ink">
                  <span className="truncate">{w}</span>
                  <IconButton size="sm" disabled={busy} label={t('settings.skip_issues_remove', { word: w })} onClick={() => void save(words.filter((x) => x !== w))}>
                    <X />
                  </IconButton>
                </li>
              ))}
            </ul>
          ) : null}
          <form onSubmit={(e) => void add(e)} className="flex items-center gap-2">
            <Input id="skip-issue" value={word} onChange={(e) => setWord(e.target.value)} placeholder={t('settings.skip_issues_placeholder')} />
            <Button type="submit" disabled={busy || !word.trim()}>
              {t('common.add')}
            </Button>
          </form>
        </div>
      }
    />
  )
}

function VaultDialog({ initial, onClose, onSaved }: { initial: Partial<Vault>; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const isNew = !initial.name
  const [name, setName] = React.useState(initial.name ?? '')
  const [title, setTitle] = React.useState(initial.title ?? '')
  const valid = /^[a-z0-9][a-z0-9_-]*$/.test(name) && title.trim().length > 0
  const save = async () => {
    const r = await act('vault.save', { name, title })
    if (r !== undefined) {
      onSaved()
      onClose()
    }
  }
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()}>
      <DialogContent
        title={isNew ? t('settings.vault_add') : t('settings.vault_edit')}
        description={t('settings.vault_dialog_hint')}
        closeLabel={t('common.close')}
        width="sm"
        footer={
          <>
            <Button onClick={onClose}>{t('common.cancel')}</Button>
            <Button variant="primary" disabled={!valid} onClick={() => void save()}>
              {t('common.save')}
            </Button>
          </>
        }
      >
        <div className="flex flex-col gap-3">
          <Field label={t('settings.vault_name')} htmlFor="v-name" hint={t('settings.vault_name_hint')}>
            <Input id="v-name" value={name} disabled={!isNew} onChange={(e) => setName(e.target.value.trim())} placeholder={NAME_EXAMPLE} />
          </Field>
          <Field label={t('settings.vault_title')} htmlFor="v-title">
            <Input id="v-title" value={title} onChange={(e) => setTitle(e.target.value)} />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}
