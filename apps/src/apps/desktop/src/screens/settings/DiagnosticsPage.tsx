// 설정 → 진단: doctor 검사
import { Button, ErrorLine, SkeletonList, Status } from '@tting-task-manager/ui'
import { RefreshCw } from 'lucide-react'
import * as React from 'react'
import type { DoctorCheck } from '../../api-types'
import { useT } from '../../i18n'
import { CodeLine } from '../../parts/code-line'
import { useLatest } from '../../shell/data'
import { SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'

export function DiagnosticsPage() {
  const t = useT()
  const doctor = useLatest('doctor.run', {})

  const groups = React.useMemo(() => {
    const m = new Map<string, DoctorCheck[]>()
    for (const c of doctor.data?.checks ?? []) m.set(c.group, [...(m.get(c.group) ?? []), c])
    // 실패가 있는 묶음을 위로
    return [...m.entries()].sort((a, b) => Number(a[1].every((c) => c.ok)) - Number(b[1].every((c) => c.ok)))
  }, [doctor.data])

  return (
    <SettingsPage title={t('settings.menu.diagnostics')} description={t('settings.menu_desc.diagnostics')}>
      <SettingsSection
        title={t('settings.doctor')}
        description={doctor.data ? t('settings.doctor_summary', { ok: doctor.data.checks.filter((c) => c.ok).length, n: doctor.data.checks.length }) : undefined}
        actions={
          <Button size="sm" variant="ghost" disabled={doctor.loading} onClick={doctor.reload}>
            <RefreshCw className={doctor.loading ? 'animate-spin' : undefined} />
            {t('settings.doctor_run')}
          </Button>
        }
      >
        {doctor.error && !doctor.data ? (
          <SettingsBlock>
            <ErrorLine onRetry={doctor.reload} retryLabel={t('common.retry')}>
              {doctor.error}
            </ErrorLine>
          </SettingsBlock>
        ) : doctor.data ? (
          groups.map(([g, list]) => (
            <div key={g}>
              <div className="px-4 pt-3 text-meta font-semibold text-ink2">{g}</div>
              <div className="divide-y divide-line">
                {list.map((c) => (
                  <SettingsRow
                    key={c.name}
                    label={<Status tone={c.ok ? 'ok' : 'danger'} label={c.name} className="text-sub text-ink" />}
                    hint={c.detail}
                    below={!c.ok && c.fix ? <CodeLine text={c.fix} /> : undefined}
                  />
                ))}
              </div>
            </div>
          ))
        ) : (
          <SettingsBlock>
            <SkeletonList rows={3} />
          </SettingsBlock>
        )}
      </SettingsSection>
    </SettingsPage>
  )
}
