// 설정 → 진단: 지식 그래프 저장소 · doctor 검사
import { Button, Card, CardBody, CardHeader, Field, Input, Segmented, Separator, SkeletonList, Status } from '@tting-os/ui'
import { RefreshCw } from 'lucide-react'
import * as React from 'react'
import type { DoctorCheck } from '../../api-types'
import { ago, useT } from '../../i18n'
import { act, useLatest } from '../../shell/data'
import { CodeLine, SettingsPage } from './parts'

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
      <div className="flex flex-col gap-4">
        <Card>
          <CardHeader
            title={t('settings.doctor')}
            description={doctor.data ? t('settings.doctor_summary', { ok: doctor.data.checks.filter((c) => c.ok).length, n: doctor.data.checks.length }) : undefined}
            actions={
              <Button size="sm" variant="ghost" disabled={doctor.loading} onClick={doctor.reload}>
                <RefreshCw className={doctor.loading ? 'animate-spin' : undefined} />
                {t('settings.doctor_run')}
              </Button>
            }
          />
          <CardBody>
            {doctor.data ? (
              <div className="flex flex-col gap-3">
                {groups.map(([g, list]) => (
                  <div key={g}>
                    <div className="pb-1 text-meta font-semibold text-ink2">{g}</div>
                    <ul className="flex flex-col">
                      {list.map((c) => (
                        <li key={c.name} className="flex min-h-8 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line py-1.5 last:border-b-0">
                          <Status tone={c.ok ? 'ok' : 'danger'} label={c.name} className="w-36 shrink-0 text-sub text-ink" />
                          <span className="min-w-0 flex-1 truncate text-meta text-ink2">{c.detail}</span>
                          {!c.ok && c.fix ? (
                            <div className="w-full pl-check-indent">
                              <CodeLine text={c.fix} />
                            </div>
                          ) : null}
                        </li>
                      ))}
                    </ul>
                  </div>
                ))}
              </div>
            ) : (
              <SkeletonList rows={3} />
            )}
          </CardBody>
        </Card>
        <KgCard />
      </div>
    </SettingsPage>
  )
}

/** Knowledge Graph 저장소: Postgres ↔ Neo4j */
function KgCard() {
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
    <Card>
      <CardHeader title={t('settings.kg_title')} description={t('settings.kg_hint')} />
      <CardBody className="flex flex-col gap-3">
        <Field inline label={t('settings.kg_backend')} className="py-0">
          <Segmented
            aria-label={t('settings.kg_backend')}
            value={backend}
            onChange={setBackend}
            options={[
              { value: 'postgres', label: 'Postgres' },
              { value: 'neo4j', label: 'Neo4j' },
            ]}
          />
        </Field>
        {backend === 'neo4j' ? (
          <div className="grid grid-cols-3 gap-3">
            <Field label={t('settings.kg_uri')} htmlFor="neo4j-uri" className="col-span-3">
              <Input id="neo4j-uri" value={uri} onChange={(e) => setUri(e.target.value)} placeholder={NEO4J_URI_EXAMPLE} />
            </Field>
            <Field label={t('settings.kg_user')} htmlFor="neo4j-user">
              <Input id="neo4j-user" value={user} onChange={(e) => setUser(e.target.value)} />
            </Field>
            <Field label={t('settings.kg_password')} htmlFor="neo4j-pw" className="col-span-2" hint={t('settings.kg_password_hint')}>
              <Input id="neo4j-pw" type="password" value={password} onChange={(e) => setPassword(e.target.value)} placeholder="••••••••" />
            </Field>
          </div>
        ) : null}
        <Separator />
        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="primary" disabled={!!busy} onClick={() => void save()}>
            {t('common.save')}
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
          <div className="flex-1" />
          {test ? <Status tone={test.ok ? 'ok' : 'danger'} label={test.detail ?? (test.ok ? t('settings.kg_ok') : t('settings.kg_fail'))} /> : null}
          {kg.data?.indexed_at ? <span className="text-meta text-ink2">{t('settings.kg_indexed_at', { when: ago(kg.data.indexed_at) })}</span> : null}
        </div>
      </CardBody>
    </Card>
  )
}
