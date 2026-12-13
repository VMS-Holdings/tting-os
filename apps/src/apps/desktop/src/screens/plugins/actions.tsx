// 플러그인 설치 · 업데이트 · 지우기와 권한 동의 대화상자 (04 §3 permissions: 설치 전에 보인다).
import { Badge, Button, DialogContent, Dialog, toast } from '@tting-os/ui'
import * as React from 'react'
import { call } from '../../api'
import type { PluginInstallResult, PluginPermissions, PluginRequires } from '../../api-types'
import { useT } from '../../i18n'
import { showError } from '../settings/parts'

type Consent = Extract<PluginInstallResult, { status: 'consent_required' }> & { kind: 'install' | 'update' }

export function usePluginActions(onDone: () => void) {
  const [busy, setBusy] = React.useState<string | null>(null)
  const [consent, setConsent] = React.useState<Consent | null>(null)
  const t = useT()

  const finish = (r: PluginInstallResult, kind: 'install' | 'update') => {
    if (r.status === 'consent_required') {
      setConsent({ ...r, kind })
      return
    }
    setConsent(null)
    if (r.status === 'current') toast(t('plugins.up_to_date'), { level: 'info' })
    else toast(t(kind === 'install' ? 'plugins.installed_toast' : 'plugins.updated_toast', { version: r.version ?? '' }), { level: 'ok' })
    onDone()
  }

  const run = async (id: string, f: () => Promise<void>) => {
    setBusy(id)
    try {
      await f()
    } catch (e) {
      showError(e)
    } finally {
      setBusy(null)
    }
  }

  const install = (id: string, consentDigest?: string) =>
    run(id, async () => finish(await call('plugins.install', { id, consent: consentDigest, version: consentDigest ? consent?.version : undefined }), 'install'))
  const update = (id: string, consentDigest?: string) =>
    run(id, async () => finish(await call('plugins.update', { id, consent: consentDigest }), 'update'))
  const remove = (id: string) =>
    run(id, async () => {
      await call('plugins.remove', { id })
      toast(t('plugins.removed_toast'), { level: 'ok' })
      onDone()
    })
  const toggle = (id: string, enabled: boolean) =>
    run(id, async () => {
      await call('plugins.toggle', { id, enabled })
      onDone()
    })

  const dialog = (
    <ConsentDialog
      consent={consent}
      busy={busy !== null}
      onCancel={() => setConsent(null)}
      onAccept={(c) => void (c.kind === 'install' ? install(c.id, c.consent) : update(c.id, c.consent))}
    />
  )
  return { busy, install, update, remove, toggle, dialog }
}

function ConsentDialog({
  consent,
  busy,
  onCancel,
  onAccept,
}: {
  consent: Consent | null
  busy: boolean
  onCancel: () => void
  onAccept: (c: Consent) => void
}) {
  const t = useT()
  if (!consent) return null
  return (
    <Dialog open onOpenChange={(o) => !o && onCancel()}>
      <DialogContent
        title={t('plugins.consent.title', { name: consent.name, version: consent.version })}
        description={t('plugins.consent.description')}
        closeLabel={t('plugins.close')}
        footer={
          <>
            <Button variant="secondary" onClick={onCancel}>
              {t('common.action.cancel')}
            </Button>
            <Button variant="primary" disabled={busy} onClick={() => onAccept(consent)} data-testid="plugin-consent-accept">
              {t(consent.kind === 'install' ? 'plugins.consent.accept_install' : 'plugins.consent.accept_update')}
            </Button>
          </>
        }
      >
        <PermissionList permissions={consent.permissions} requires={consent.requires} />
      </DialogContent>
    </Dialog>
  )
}

/** 권한 · 요구 목록 (동의 대화상자 · 상세 정보 같이 쓴다) */
export function PermissionList({ permissions, requires }: { permissions?: PluginPermissions; requires?: PluginRequires }) {
  const t = useT()
  const rows: { label: string; items: string[]; code?: boolean }[] = [
    { label: t('plugins.perm.network'), items: (permissions?.network ?? []).map((h) => (h === '*' ? t('plugins.perm.network_any') : h)) },
    { label: t('plugins.perm.filesystem'), items: (permissions?.filesystem ?? []).map((f) => t(`plugins.perm.fs_${f.replace(':', '_')}`)) },
    { label: t('plugins.perm.run'), items: permissions?.run ?? [], code: true },
    { label: t('plugins.perm.plugins'), items: (requires?.plugins ?? []).map((p) => p.id), code: true },
    { label: t('plugins.perm.mcp'), items: (requires?.mcp ?? []).map((m) => m.provider) },
  ].filter((r) => r.items.length > 0)
  if (!rows.length) return <p className="text-sub text-ink2">{t('plugins.perm.none')}</p>
  return (
    <ul className="flex flex-col gap-3">
      {rows.map((r) => (
        <li key={r.label} className="flex flex-col gap-1">
          <span className="text-sub font-medium text-ink">{r.label}</span>
          <span className="flex flex-wrap gap-1">
            {r.items.map((i) => (
              <Badge key={i} tone="outline" className={r.code ? 'font-mono' : undefined}>
                {i}
              </Badge>
            ))}
          </span>
        </li>
      ))}
    </ul>
  )
}
