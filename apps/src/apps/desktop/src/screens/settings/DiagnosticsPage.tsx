// 설정 → 진단: 지식 그래프 저장소 · doctor 검사
import { Button, ErrorLine, Input, Segmented, SkeletonList, Status } from '@tting-os/ui'
import { RefreshCw } from 'lucide-react'
import * as React from 'react'
import type { DoctorCheck } from '../../api-types'
import { ago, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { CodeLine, SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'

const NEO4J_URI_EXAMPLE = 'bolt://127.0.0.1:7787'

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
      <KgSection />
    </SettingsPage>
  )
}

/** Knowledge Graph 저장소: Postgres ↔ Neo4j */
function KgSection() {
  const t = useT()
  const kg = useLatest('settings.kg', {}, { scopes: ['settings'] })
  const [backend, setBackend] = React.useState<'postgres' | 'neo4j'>('postgres')
  const [uri, setUri] = React.useState('')
  const [user, setUser] = React.useState('')
  const [password, setPassword] = React.useState('')
  const [test, setTest] = React.useState<{ ok: boolean; detail?: string } | null>(null)
  const [busy, setBusy] = React.useState<string | null>(null)

  React.useEffect(() => {
    if (!kg.data) return
    setBackend(kg.data.backend)
    setUri(kg.data.neo4j?.uri ?? '')
    setUser(kg.data.neo4j?.user ?? '')
  }, [kg.data])

  const run = async (name: string, f: () => Promise<unknown>) => {
    setBusy(name)
    await f()
    setBusy(null)
  }
  const save = () =>
    run('save', async () => {
      const r = await act('settings.set_kg', backend === 'neo4j' ? { backend, neo4j: { uri, user, ...(password ? { password } : {}) } } : { backend })
      if (r !== undefined) kg.reload()
    })

  return (
    <SettingsSection title={t('settings.kg_title')} description={t('settings.kg_hint')}>
      <SettingsRow label={t('settings.kg_backend')}>
        <Segmented
          aria-label={t('settings.kg_backend')}
          value={backend}
          onChange={setBackend}
          options={[
            { value: 'postgres', label: 'Postgres' },
            { value: 'neo4j', label: 'Neo4j' },
          ]}
        />
      </SettingsRow>
      {backend === 'neo4j' ? (
        <>
          <SettingsRow htmlFor="neo4j-uri" label={t('settings.kg_uri')}>
            <Input id="neo4j-uri" size="sm" className="w-field" value={uri} onChange={(e) => setUri(e.target.value)} placeholder={NEO4J_URI_EXAMPLE} />
          </SettingsRow>
          <SettingsRow htmlFor="neo4j-user" label={t('settings.kg_user')}>
            <Input id="neo4j-user" size="sm" className="w-field" value={user} onChange={(e) => setUser(e.target.value)} />
          </SettingsRow>
          <SettingsRow htmlFor="neo4j-pw" label={t('settings.kg_password')} hint={t('settings.kg_password_hint')}>
            <Input id="neo4j-pw" size="sm" className="w-field" type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder="••••••••" />
          </SettingsRow>
        </>
      ) : null}
      <SettingsRow
        label={test ? <Status tone={test.ok ? 'ok' : 'danger'} label={test.detail ?? (test.ok ? t('settings.kg_ok') : t('settings.kg_fail'))} /> : undefined}
        hint={kg.data?.indexed_at ? t('settings.kg_indexed_at', { when: ago(kg.data.indexed_at) }) : undefined}
      >
        <Button
          size="sm"
          disabled={!!busy}
          onClick={() =>
            void run('sync', async () => {
              await act('settings.sync_neo4j', {})
              kg.reload()
            })
          }
        >
          {t('settings.kg_index_now')}
        </Button>
        {backend === 'neo4j' ? (
          <Button
            size="sm"
            disabled={!!busy}
            onClick={() =>
              void run('test', async () => {
                setTest((await act('settings.test_neo4j', {})) ?? { ok: false })
              })
            }
          >
            {t('settings.kg_test')}
          </Button>
        ) : null}
        <Button size="sm" variant="primary" disabled={!!busy} onClick={() => void save()}>
          {t('common.save')}
        </Button>
      </SettingsRow>
    </SettingsSection>
  )
}
