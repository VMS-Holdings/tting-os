// 모델 제공자 API 키. 값은 키 저장소로만 가고 화면은 "저장됨" 여부만 안다 (02 §3-2).
import * as React from 'react'
import { Badge, Button, Input, toast } from '@tting-os/ui'
import { call } from '../../api'
import { useT } from '../../i18n'
import { SettingsPage, SettingsRow, SettingsSection, showError } from './parts'
import { useSettings } from './useSettings'

const PROVIDERS = [
  { id: 'anthropic', name: 'Anthropic' },
  { id: 'openai', name: 'OpenAI' },
  { id: 'google', name: 'Google' },
] as const

export function AgentsPage() {
  const t = useT()
  const { data } = useSettings()
  if (!data) return null
  return (
    <SettingsPage title={t('settings.menu.agents')} description={t('settings.agents.description')}>
      {PROVIDERS.map((p) => (
        <ProviderKey key={p.id} id={p.id} name={p.name} set={data.secrets.some((s) => s.key === `providers/${p.id}/api_key` && s.set)} />
      ))}
    </SettingsPage>
  )
}

function ProviderKey({ id, name, set }: { id: string; name: string; set: boolean }) {
  const t = useT()
  const { reload } = useSettings()
  const [value, setValue] = React.useState('')
  const [busy, setBusy] = React.useState(false)
  const key = `providers/${id}/api_key`
  const run = async (f: () => Promise<unknown>, done: string) => {
    setBusy(true)
    try {
      await f()
      setValue('')
      toast(done, { level: 'ok' })
      await reload()
    } catch (e) {
      showError(e)
    } finally {
      setBusy(false)
    }
  }
  return (
    <SettingsSection title={name}>
      <SettingsRow htmlFor={`key-${id}`} label={t('settings.agents.api_key')}>
        <Badge tone={set ? 'accent' : 'outline'}>{set ? t('settings.agents.key_set') : t('settings.agents.key_not_set')}</Badge>
      </SettingsRow>
      <form
        className="flex items-center gap-2 px-4 py-3"
        onSubmit={(e) => {
          e.preventDefault()
          if (value.trim()) void run(() => call('settings.set_secret', { key, value }), t('settings.agents.key_saved', { provider: name }))
        }}
      >
        <Input
          id={`key-${id}`}
          type="password"
          autoComplete="off"
          className="flex-1"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder={t('settings.agents.key_placeholder')}
        />
        <Button type="submit" size="sm" variant="primary" disabled={busy || !value.trim()}>
          {t('common.action.save')}
        </Button>
        {set ? (
          <Button
            type="button"
            size="sm"
            variant="danger"
            disabled={busy}
            onClick={() => void run(() => call('settings.delete_secret', { key }), t('settings.agents.key_deleted', { provider: name }))}
          >
            {t('settings.agents.remove_key')}
          </Button>
        ) : null}
      </form>
    </SettingsSection>
  )
}
