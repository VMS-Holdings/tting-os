import {
  AlertDialog,
  Badge,
  Button,
  Card,
  Dialog,
  DialogContent,
  Dot,
  EmptyState,
  Field,
  IconButton,
  Input,
  ListRow,
  Menu,
  MenuContent,
  MenuItem,
  MenuSeparator,
  MenuTrigger,
  SkeletonList,
  toast,
} from '@tting-os/ui'
import { Archive, MoreHorizontal, Plus, RefreshCw } from 'lucide-react'
import * as React from 'react'
import type { Vault, VaultStorage } from '../../api-types'
import { ago, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'

const NAME_EXAMPLE = 'work'
const STORAGE_EXAMPLE = 's3://bucket'

export function VaultsTab({ active }: { active: boolean }) {
  const t = useT()
  const vaults = useLatest('vault.list', {}, { active, scopes: ['vaults'] })
  const [edit, setEdit] = React.useState<Partial<Vault> | null>(null)
  const [del, setDel] = React.useState<Vault | null>(null)

  const sync = async (v: Vault) => {
    if ((await act('vault.sync', { name: v.name })) !== undefined) {
      toast(t('settings.vault_synced', { name: v.title }), { level: 'ok' })
      vaults.reload()
    }
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-2">
        <p className="min-w-0 flex-1 text-sub text-ink2">{t('settings.vaults_hint')}</p>
        <Button size="sm" onClick={vaults.reload} variant="ghost">
          <RefreshCw />
          {t('common.refresh')}
        </Button>
        <Button size="sm" variant="primary" onClick={() => setEdit({})}>
          <Plus />
          {t('settings.vault_add')}
        </Button>
      </div>
      <Card className="p-1">
        {!vaults.data ? (
          <SkeletonList className="p-2" />
        ) : vaults.data.items.length === 0 ? (
          <EmptyState compact icon={<Archive />} title={t('settings.vault_empty')} />
        ) : (
          vaults.data.items.map((v) => (
            <ListRow
              key={v.name}
              interactive={false}
              leading={<Dot tone={v.status.ok === false ? 'danger' : v.status.ok || !v.storage ? 'ok' : 'idle'} />}
              title={
                <span className="flex items-center gap-2">
                  <span className="font-medium">{v.title}</span>
                  <span className="font-mono text-meta text-ink2">{v.name}</span>
                  {v.default ? <Badge tone="accent">{t('settings.vault_default')}</Badge> : null}
                </span>
              }
              subtitle={`${v.storage ? storageUrl(v.storage) : t('settings.vault_local_only')} · ${v.retention_days ? t('settings.vault_retention', { n: v.retention_days }) : t('settings.vault_keep_forever')}`}
              meta={
                <span>
                  {!v.storage
                    ? t('settings.vault_local_only')
                    : v.status.ok === false
                      ? t('settings.vault_sync_failed')
                      : v.status.at
                        ? t('settings.vault_synced_at', { when: ago(v.status.at) })
                        : t('settings.vault_never_synced')}
                </span>
              }
              actions={
                <>
                  <IconButton label={t('settings.vault_sync')} onClick={() => void sync(v)}>
                    <RefreshCw />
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
                </>
              }
            />
          ))
        )}
      </Card>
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
    </div>
  )
}

function VaultDialog({ initial, onClose, onSaved }: { initial: Partial<Vault>; onClose: () => void; onSaved: () => void }) {
  const t = useT()
  const isNew = !initial.name
  const [name, setName] = React.useState(initial.name ?? '')
  const [title, setTitle] = React.useState(initial.title ?? '')
  const [storage, setStorage] = React.useState(initial.storage ? storageUrl(initial.storage) : '')
  const parsed = parseStorage(storage, initial.storage ?? null)
  const [days, setDays] = React.useState(initial.retention_days ? String(initial.retention_days) : '')
  const valid = /^[a-z0-9_-]+$/.test(name) && title.trim().length > 0 && parsed !== undefined
  const save = async () => {
    const r = await act('vault.save', { name, title, storage: parsed ?? null, retention_days: days ? Number(days) : null })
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
          <Field label={t('settings.vault_storage')} htmlFor="v-storage" hint={t('settings.vault_storage_hint')}>
            <Input id="v-storage" value={storage} onChange={(e) => setStorage(e.target.value)} placeholder={STORAGE_EXAMPLE} />
          </Field>
          <Field label={t('settings.vault_retention_label')} htmlFor="v-days" hint={t('settings.vault_retention_hint')}>
            <Input id="v-days" type="number" min={1} value={days} onChange={(e) => setDays(e.target.value)} />
          </Field>
        </div>
      </DialogContent>
    </Dialog>
  )
}

/** `s3://bucket · ap-northeast-2` 표시용 */
function storageUrl(s: VaultStorage): string {
  return `${s.provider}://${s.bucket}${s.region ? ` · ${s.region}` : ''}`
}

/** 입력 `s3://bucket` → 저장소 객체. 빈칸이면 null(로컬 전용), 형식이 틀리면 undefined. 리전·인증 등 나머지는 기존 값 유지 */
function parseStorage(input: string, prev: VaultStorage | null): VaultStorage | null | undefined {
  const v = input.split('·')[0]!.trim()
  if (!v) return null
  const m = /^([a-z0-9]+):\/\/([a-z0-9.-]{3,63})\/?$/.exec(v)
  if (!m) return undefined
  return { ...(prev ?? {}), provider: m[1]!, bucket: m[2]! }
}
