// 플러그인 설치 · 업데이트 · 지우기와 권한 동의 대화상자 (권한은 설치 전에 보인다).
import { Badge, Button, DialogContent, Dialog, Spinner, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import type { PluginInstallResult, PluginPermissions, PluginRequires } from '../../api-types'
import { tKey, useT } from '../../i18n'
import { scopeLabel } from '../../parts/plugin-grants'
import { act } from '../../shell/data'
import { go } from '../../shell/nav'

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
    if (kind === 'install') go({ screen: 'plugins', key: r.id })
  }

  const run = async <R,>(id: string, job: () => Promise<R | undefined>, then: (r: R) => void) => {
    setBusy(id)
    const r = await job()
    setBusy(null)
    if (r !== undefined) then(r)
  }

  const install = (id: string, consentDigest?: string) =>
    run(id, () => act('plugins.install', { id, consent: consentDigest, version: consentDigest ? consent?.version : undefined }), (r) => finish(r, 'install'))
  const update = (id: string, consentDigest?: string) =>
    run(id, () => act('plugins.update', { id, consent: consentDigest }), (r) => finish(r, 'update'))
  const remove = (id: string) =>
    run(id, () => act('plugins.remove', { id }), () => {
      toast(t('plugins.removed_toast'), { level: 'ok' })
      onDone()
    })
  const toggle = (id: string, enabled: boolean) => run(id, () => act('plugins.toggle', { id, enabled }), onDone)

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

/** 설치하는 동안 단추 안에 보이는 것 (이름은 스피너가 읽어 준다) */
export function Installing() {
  const t = useT()
  return (
    <>
      <Spinner label={t('plugins.installing')} className="size-3.5" />
      <span aria-hidden>{t('plugins.installing')}</span>
    </>
  )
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
              {t('common.cancel')}
            </Button>
            <Button variant="primary" disabled={busy} onClick={() => onAccept(consent)} data-testid="plugin-consent-accept">
              {busy && consent.kind === 'install' ? <Installing /> : t(consent.kind === 'install' ? 'plugins.consent.accept_install' : 'plugins.consent.accept_update')}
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
    { label: t('plugins.perm.filesystem'), items: (permissions?.filesystem ?? []).map((f) => tKey(`plugins.perm.fs_${f.replace(':', '_')}`)) },
    { label: t('plugins.perm.run'), items: permissions?.run ?? [], code: true },
    { label: t('plugins.perm.app'), items: (permissions?.app ?? []).map(scopeLabel) },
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
