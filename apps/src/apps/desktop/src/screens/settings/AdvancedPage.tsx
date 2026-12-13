import * as React from 'react'
import { Button, Input, Select, Textarea, toast } from '@tting-os/ui'
import { call, shell } from '../../api'
import { useT } from '../../i18n'
import { SettingsPage, SettingsRow, SettingsSection, showError } from './parts'
import { useSettings } from './useSettings'

export function AdvancedPage() {
  const t = useT()
  const { data, reload } = useSettings()
  const [raw, setRaw] = React.useState<string | null>(null)
  const [restart, setRestart] = React.useState(false)
  const [showPaths, setShowPaths] = React.useState(false)
  if (!data) return null

  const save = async (path: string, value: unknown) => {
    try {
      const r = await call<{ restart_required: boolean }>('settings.set', { path, value, revision: data.revision })
      if (r.restart_required) setRestart(true)
      await reload()
    } catch (e) {
      showError(e)
    }
  }
  const saveRaw = async () => {
    try {
      await call('settings.save_raw', { raw: raw ?? data.raw, revision: data.revision })
      setRaw(null)
      setRestart(true)
      toast(t('common.state.saved'), { level: 'ok' })
      await reload()
    } catch (e) {
      showError(e)
    }
  }

  return (
    <SettingsPage title={t('settings.menu.advanced')} description={t('settings.advanced.description')}>
      {restart ? (
        <div className="flex items-center justify-between gap-3 rounded-xl border border-warn px-4 py-3">
          <p className="text-sub text-ink">{t('settings.advanced.restart_required')}</p>
          <Button
            size="sm"
            variant="primary"
            onClick={() => {
              setRestart(false)
              void shell('restart_servers')
            }}
          >
            {t('common.action.restart_now')}
          </Button>
        </div>
      ) : null}
      <SettingsSection title={t('settings.advanced.ports')}>
        <PortRow label={t('settings.advanced.app_port')} value={data.ports.app} onSave={(v) => void save('ports.app', v)} />
        <PortRow label={t('settings.advanced.memory_port')} value={data.ports.memory} onSave={(v) => void save('ports.memory', v)} />
      </SettingsSection>
      <SettingsSection>
        <SettingsRow label={t('settings.advanced.db_mode')}>
          <Select
            className="w-56"
            aria-label={t('settings.advanced.db_mode')}
            value={data.db.mode}
            onValueChange={(v) => void save('db.mode', v)}
            options={(['embedded', 'external'] as const).map((v) => ({ value: v, label: t(`settings.db.${v}`) }))}
          />
        </SettingsRow>
        {data.db.mode === 'external' ? (
          <>
            <TextRow label={t('settings.db.host')} value={data.db.external.host} onSave={(v) => void save('db.external.host', v)} />
            <PortRow label={t('settings.db.port')} value={data.db.external.port} onSave={(v) => void save('db.external.port', v)} />
            <TextRow label={t('settings.db.user')} value={data.db.external.user} onSave={(v) => void save('db.external.user', v)} />
            <DbPassword set={data.secrets.some((s) => s.key === 'db/password' && s.set)} onSaved={() => setRestart(true)} />
          </>
        ) : null}
      </SettingsSection>
      <SettingsSection title={t('settings.advanced.raw')}>
        <div className="flex flex-col gap-2 px-4 py-3">
          <p className="text-meta text-ink2">{t('settings.advanced.raw_hint')}</p>
          <Textarea
            aria-label={t('settings.advanced.raw')}
            className="h-80 font-mono"
            spellCheck={false}
            value={raw ?? data.raw}
            onChange={(e) => setRaw(e.target.value)}
          />
          <div className="flex justify-end gap-2">
            <Button size="sm" variant="ghost" disabled={raw === null} onClick={() => setRaw(null)}>
              {t('common.action.cancel')}
            </Button>
            <Button size="sm" variant="primary" disabled={raw === null || raw === data.raw} onClick={() => void saveRaw()}>
              {t('common.action.save')}
            </Button>
          </div>
        </div>
      </SettingsSection>
      <div className="flex flex-col gap-2">
        <Button size="sm" variant="link" className="self-start" onClick={() => setShowPaths((v) => !v)}>
          {t('settings.advanced.paths')}
        </Button>
        {showPaths ? (
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-meta">
            {Object.entries(data.paths).map(([k, v]) => (
              <React.Fragment key={k}>
                <dt className="font-mono text-ink2">{k}</dt>
                <dd className="truncate font-mono text-ink">{v}</dd>
              </React.Fragment>
            ))}
          </dl>
        ) : null}
      </div>
    </SettingsPage>
  )
}

function PortRow({ label, value, onSave }: { label: string; value: number; onSave: (v: number) => void }) {
  const [v, setV] = React.useState(String(value))
  React.useEffect(() => setV(String(value)), [value])
  const n = Number(v)
  const ok = Number.isInteger(n) && n >= 1024 && n <= 65535
  return (
    <SettingsRow label={label}>
      <Input
        aria-label={label}
        inputMode="numeric"
        className="w-24 font-mono"
        value={v}
        onChange={(e) => setV(e.target.value)}
        onBlur={() => ok && n !== value && onSave(n)}
        aria-invalid={!ok}
      />
    </SettingsRow>
  )
}

function TextRow({ label, value, onSave }: { label: string; value: string; onSave: (v: string) => void }) {
  const [v, setV] = React.useState(value)
  React.useEffect(() => setV(value), [value])
  return (
    <SettingsRow label={label}>
      <Input aria-label={label} className="w-56 font-mono" value={v} onChange={(e) => setV(e.target.value)} onBlur={() => v.trim() && v !== value && onSave(v.trim())} />
    </SettingsRow>
  )
}

function DbPassword({ set, onSaved }: { set: boolean; onSaved: () => void }) {
  const t = useT()
  const { reload } = useSettings()
  const [v, setV] = React.useState('')
  return (
    <form
      className="flex items-center justify-between gap-4 px-4 py-3"
      onSubmit={async (e) => {
        e.preventDefault()
        try {
          await call('settings.set_secret', { key: 'db/password', value: v })
          setV('')
          onSaved()
          await reload()
        } catch (err) {
          showError(err)
        }
      }}
    >
      <label htmlFor="db-password" className="text-body text-ink">
        {t('settings.db.password')}
      </label>
      <div className="flex items-center gap-2">
        <Input
          id="db-password"
          type="password"
          autoComplete="off"
          className="w-56"
          value={v}
          onChange={(e) => setV(e.target.value)}
          placeholder={set ? t('settings.agents.key_set') : t('settings.agents.key_not_set')}
        />
        <Button type="submit" size="sm" variant="primary" disabled={!v}>
          {t('common.action.save')}
        </Button>
      </div>
    </form>
  )
}
