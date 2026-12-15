// 시스템 주기 작업: 수집 · 정리 · 지식 · 지켜보기가 도는 간격과 켜기 · 끄기.
import { Badge, Button, ErrorLine, Input, SkeletonList, Switch, toast } from '@tting-os/ui'
import * as React from 'react'
import type { LoopSetting } from '../../api-types'
import { useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { go } from '../../shell/nav'
import { SettingsBlock, SettingsRow, SettingsSection } from '../settings/parts'

const KNOWN_LOOPS = ['collect', 'enrich', 'knowledge', 'knowledge_layers', 'watch'] as const
const isKnownLoop = (n: string): n is (typeof KNOWN_LOOPS)[number] => (KNOWN_LOOPS as readonly string[]).includes(n)

export function LoopsSection() {
  const t = useT()
  const q = useLatest('settings.loops', {}, { scopes: ['settings'] })
  return (
    <SettingsSection description={t('batch.loops_hint')}>
      {q.error && !q.data ? (
        <SettingsBlock>
          <ErrorLine onRetry={q.reload} retryLabel={t('common.retry')}>
            {q.error}
          </ErrorLine>
        </SettingsBlock>
      ) : !q.data ? (
        <SettingsBlock>
          <SkeletonList />
        </SettingsBlock>
      ) : (
        q.data.items.map((l) => <LoopRow key={l.name} l={l} onSaved={(items) => q.set({ items })} />)
      )}
    </SettingsSection>
  )
}

function LoopRow({ l, onSaved }: { l: LoopSetting; onSaved: (items: LoopSetting[]) => void }) {
  const t = useT()
  const known = isKnownLoop(l.name) ? l.name : null
  const name = known ? t(`batch.loop_${known}`) : l.name
  const [minutes, setMinutes] = React.useState(String(l.every_minutes))
  React.useEffect(() => setMinutes(String(l.every_minutes)), [l.every_minutes])
  const save = async (p: { every_minutes?: number; enabled?: boolean; weekdays_only?: boolean }) => {
    const r = await act('settings.set_loop', { name: l.name, ...p })
    if (r) {
      onSaved(r.items)
      toast(t('batch.loop_saved', { name }), { level: 'ok' })
    }
  }
  const commit = () => {
    const n = Math.round(Number(minutes))
    if (!Number.isFinite(n) || minutes.trim() === '') return setMinutes(String(l.every_minutes))
    const clamped = Math.min(l.max_minutes, Math.max(l.min_minutes, n))
    setMinutes(String(clamped))
    if (clamped !== l.every_minutes) void save({ every_minutes: clamped })
  }
  return (
    <SettingsRow
      data-loop={l.name}
      label={
        <span className="flex flex-wrap items-center gap-2">
          {name}
          <Badge tone="outline">{t(`batch.server_${l.server}`)}</Badge>
        </span>
      }
      hint={known ? t(`batch.loop_desc_${known}`) : undefined}
      below={
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <label className="flex items-center gap-2 text-meta text-ink2">
            {t('batch.every_minutes')}
            <Input
              type="number"
              inputMode="numeric"
              size="sm"
              className="w-20"
              min={l.min_minutes}
              max={l.max_minutes}
              value={minutes}
              disabled={!l.enabled}
              onChange={(e) => setMinutes(e.target.value)}
              onBlur={commit}
              onKeyDown={(e) => e.key === 'Enter' && commit()}
            />
            <span>{t('batch.minutes_range', { min: l.min_minutes, max: l.max_minutes, def: l.default_minutes })}</span>
          </label>
          {l.weekdays_only !== null ? (
            <label className="flex items-center gap-2 text-meta text-ink2">
              <Switch checked={l.weekdays_only} disabled={!l.enabled} onCheckedChange={(on) => void save({ weekdays_only: on })} aria-label={t('batch.weekdays_only')} />
              {t('batch.weekdays_only')}
            </label>
          ) : null}
          {l.model_role ? (
            <span className="flex items-center gap-1 text-meta text-ink2">
              {t(`batch.model_role_${l.model_role}`)}
              <Button variant="link" size="sm" onClick={() => go({ screen: 'settings', tab: 'models' })}>
                {t('batch.change_model')}
              </Button>
            </span>
          ) : null}
        </div>
      }
    >
      <Switch checked={l.enabled} onCheckedChange={(on) => void save({ enabled: on })} aria-label={t('batch.loop_enabled')} />
    </SettingsRow>
  )
}
