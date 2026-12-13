// 설정 → 플러그인 (02 §5-1): 채널 · 자동 업데이트, 설치된 플러그인별 설정 · 비밀 · MCP 등록 명령.
// 목록 · 설치는 레일의 플러그인 화면이 한다 (04 §1-1).
import { Button, Input, Select, Switch } from '@tting-os/ui'
import * as React from 'react'
import { call } from '../../api'
import type { PluginItem, PluginSetting } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { CodeLine } from './common'
import { SettingsPage, SettingsRow, SettingsSection, showError } from './parts'
import { useSettings } from './useSettings'

export function PluginsPage() {
  const t = useT()
  const { data, reload } = useSettings()
  const list = useLatest('plugins.list', {}, { scopes: ['plugins'] })
  if (!data) return null
  const set = async (path: 'plugins.channel' | 'plugins.auto_update', value: unknown) => {
    try {
      await call('settings.set', { path, value, revision: data.revision })
      await reload()
    } catch (e) {
      showError(e)
    }
  }
  const installed = (list.data?.items ?? []).filter((p) => !p.builtin && !p.broken)
  return (
    <SettingsPage title={t('settings.menu.plugins')} description={t('settings.menu_desc.plugins')}>
      <SettingsSection>
        <SettingsRow label={t('plugins.settings_channel')} hint={t('plugins.settings_channel_hint')}>
          <Select
            size="sm"
            aria-label={t('plugins.settings_channel')}
            value={data.plugins?.channel ?? 'stable'}
            onValueChange={(v) => void set('plugins.channel', v)}
            options={[
              { value: 'stable', label: t('plugins.channel_stable') },
              { value: 'beta', label: t('plugins.channel_beta') },
            ]}
          />
        </SettingsRow>
        <SettingsRow htmlFor="plugins-auto" label={t('plugins.settings_auto_update')} hint={t('plugins.settings_auto_update_hint')}>
          <Switch id="plugins-auto" checked={data.plugins?.auto_update ?? true} onCheckedChange={(v) => void set('plugins.auto_update', v)} />
        </SettingsRow>
        <SettingsRow label={t('plugins.settings_repo')} hint={data.plugins?.repo}>
          <Button size="sm" onClick={() => go({ screen: 'plugins' })}>
            {t('plugins.open_screen')}
          </Button>
        </SettingsRow>
      </SettingsSection>
      {installed.length === 0 ? <p className="text-sub text-ink2">{t('plugins.settings_none')}</p> : null}
      {installed.map((p) => (
        <PluginSettings key={p.id} p={p} revision={data.revision} onSaved={() => void Promise.all([reload(), list.reload()])} />
      ))}
    </SettingsPage>
  )
}

function PluginSettings({ p, revision, onSaved }: { p: PluginItem; revision: string; onSaved: () => void }) {
  const t = useT()
  const run = async (f: () => Promise<unknown>) => {
    try {
      await f()
      onSaved()
    } catch (e) {
      showError(e)
    }
  }
  const configure = (key: string, value: unknown) => run(() => call('plugins.configure', { id: p.id, key, value, revision }))
  return (
    <SettingsSection title={p.name}>
      <SettingsRow htmlFor={`plg-${p.id}-auto`} label={t('plugins.auto_update')} hint={t('plugins.version_line', { version: p.version ?? '' })}>
        <Switch
          id={`plg-${p.id}-auto`}
          checked={!!p.auto_update}
          disabled={p.dev}
          onCheckedChange={(on) => void run(() => call('plugins.auto_update', { id: p.id, on }))}
        />
      </SettingsRow>
      {(p.settings ?? []).map((s) =>
        s.type === 'secret' ? (
          <SecretRow key={s.key} p={p} s={s} set={!!p.secrets?.find((x) => x.key === s.key)?.set} onSaved={onSaved} />
        ) : (
          <SettingRow key={s.key} s={s} value={p.values?.[s.key]} onChange={(v) => void configure(s.key, v)} />
        ),
      )}
      {p.mcp ? (
        <SettingsRow label={t('plugins.mcp_command')} hint={t('plugins.mcp_command_hint')}>
          <div className="w-field">
            <CodeLine text={p.mcp.commands.claude} />
          </div>
        </SettingsRow>
      ) : null}
    </SettingsSection>
  )
}

/** 매니페스트 settings[] 하나를 그 타입의 칸으로 (b02 §2-1) */
function SettingRow({ s, value, onChange }: { s: PluginSetting; value: unknown; onChange: (v: unknown) => void }) {
  const t = useT()
  const vaults = useLatest('vault.list', {}, { skip: s.type !== 'vault' }).data?.items ?? []
  const [draft, setDraft] = React.useState(value == null ? '' : String(value))
  React.useEffect(() => setDraft(value == null ? '' : String(value)), [value])
  const hint = s.description ?? undefined
  if (s.type === 'toggle')
    return (
      <SettingsRow label={s.label} hint={hint}>
        <Switch checked={value === true} onCheckedChange={(v) => onChange(v)} aria-label={s.label} />
      </SettingsRow>
    )
  if (s.type === 'select' || (s.type === 'model' && s.options.length > 0) || s.type === 'vault') {
    const opts =
      s.type === 'vault'
        ? vaults.map((v) => v.name).concat(String(value ?? '')).filter((v, i, a) => v && a.indexOf(v) === i)
        : s.options.map(String).concat(s.type === 'model' && value != null && !s.options.map(String).includes(String(value)) ? [String(value)] : [])
    return (
      <SettingsRow label={s.label} hint={hint}>
        <Select
          size="sm"
          aria-label={s.label}
          value={value == null ? undefined : String(value)}
          onValueChange={(v) => onChange(s.options.find((o) => String(o) === v) ?? v)}
          options={opts.map((o, i) => ({ value: o, label: s.optionLabels?.[i] ?? o }))}
        />
      </SettingsRow>
    )
  }
  const commit = () => {
    if (draft === (value == null ? '' : String(value))) return
    if (s.type === 'number') {
      const n = Number(draft)
      if (draft.trim() === '' || Number.isNaN(n)) return setDraft(String(value ?? ''))
      onChange(n)
    } else onChange(draft)
  }
  return (
    <SettingsRow label={s.label} hint={hint}>
      <Input
        size="sm"
        className="w-field-sm"
        type={s.type === 'number' ? 'number' : s.type === 'time' ? 'time' : 'text'}
        min={s.min}
        max={s.max}
        step={s.step}
        maxLength={s.maxLength}
        placeholder={s.placeholder ?? (s.type === 'text' && s.default === '' ? t('plugins.setting_default') : undefined)}
        value={draft}
        aria-label={s.label}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => e.key === 'Enter' && commit()}
      />
    </SettingsRow>
  )
}

/** 비밀은 쓰기만 한다. 저장하면 칸을 비운다 (02 §3-2). */
function SecretRow({ p, s, set, onSaved }: { p: PluginItem; s: PluginSetting; set: boolean; onSaved: () => void }) {
  const t = useT()
  const [value, setValue] = React.useState('')
  const save = async () => {
    try {
      await call('plugins.set_secret', { id: p.id, key: s.key, value })
      setValue('')
      onSaved()
    } catch (e) {
      showError(e)
    }
  }
  const remove = async () => {
    try {
      await call('plugins.delete_secret', { id: p.id, key: s.key })
      onSaved()
    } catch (e) {
      showError(e)
    }
  }
  return (
    <SettingsRow label={s.label} hint={s.description ?? (set ? t('plugins.secret_set') : t('plugins.secret_unset'))}>
      <Input size="sm" className="w-field-sm" type="password" autoComplete="off" value={value} aria-label={s.label} onChange={(e) => setValue(e.target.value)} />
      <Button size="sm" disabled={!value.trim()} onClick={() => void save()}>
        {t('common.action.save')}
      </Button>
      {set ? (
        <Button size="sm" variant="ghost" onClick={() => void remove()}>
          {t('plugins.secret_delete')}
        </Button>
      ) : null}
    </SettingsRow>
  )
}
