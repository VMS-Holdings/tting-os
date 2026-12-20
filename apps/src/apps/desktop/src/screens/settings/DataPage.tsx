// 설정 → 가져오기 · 내보내기: 날짜별 데이터 폴더로 내보내고, 그 형식의 폴더를 가져온다. AI 가 다른 자료를 바꿔 넣을 폴더도 여기서 만든다.
import { Badge, Button, Checkbox, ErrorLine, Input, Segmented, Select } from '@tting-task-manager/ui'
import { Copy, Download, FolderOpen, FolderPlus, Upload } from 'lucide-react'
import * as React from 'react'
import { call, inTauri, pickFolder, revealPath } from '../../api'
import type { DataExport, DataMode, DataProblem, DataSection, DataTally } from '../../api-types'
import { type MsgKey, useT } from '../../i18n'
import { copyText } from '../../shell/clipboard'
import { act, useLatest } from '../../shell/data'
import { go, CLI_SETUP } from '../../shell/nav'
import { DATA_KINDS, DATA_SECTIONS, nothingToDo, totals } from './data-model'
import { SettingsBlock, SettingsPage, SettingsRow, SettingsSection } from './parts'

const MODES: DataMode[] = ['merge', 'add_only', 'overwrite']
const PROBLEMS_SHOWN = 10

export function DataPage() {
  const t = useT()
  const info = useLatest('data.info', {})
  return (
    <SettingsPage title={t('settings.menu.data')} description={t('settings.menu_desc.data')}>
      {info.error && !info.data ? <ErrorLine onRetry={info.reload} retryLabel={t('common.retry')}>{info.error}</ErrorLine> : null}
      <ExportSection defaultDir={info.data?.default_dir ?? ''} />
      <ImportSection />
      <AiSection />
    </SettingsPage>
  )
}

/** 폴더 경로: 앱에서는 OS 창으로 고르고, 그 밖에서는 적는다 */
function FolderField({ id, value, onChange, label }: { id: string; value: string; onChange: (v: string) => void; label: string }) {
  const t = useT()
  const pick = async () => {
    const dir = await pickFolder()
    if (dir) onChange(dir)
  }
  return (
    <div className="flex min-w-0 items-center gap-2">
      <Input id={id} aria-label={label} className="min-w-0 flex-1 font-mono" value={value} spellCheck={false} onChange={(e) => onChange(e.target.value)} />
      {inTauri ? (
        <Button size="sm" variant="secondary" onClick={() => void pick()}>
          <FolderOpen />
          {t('settings.data.pick')}
        </Button>
      ) : null}
    </div>
  )
}

function ExportSection({ defaultDir }: { defaultDir: string }) {
  const t = useT()
  const [sections, setSections] = React.useState<DataSection[]>([...DATA_SECTIONS])
  const [whole, setWhole] = React.useState<'all' | 'range'>('all')
  const [from, setFrom] = React.useState('')
  const [until, setUntil] = React.useState('')
  const [dir, setDir] = React.useState<string | null>(null)
  const [busy, setBusy] = React.useState(false)
  const [done, setDone] = React.useState<DataExport | null>(null)
  const folder = dir ?? defaultDir
  const toggle = (s: DataSection, on: boolean) => setSections((list) => (on ? DATA_SECTIONS.filter((x) => x === s || list.includes(x)) : list.filter((x) => x !== s)))
  const badRange = whole === 'range' && ((!from && !until) || (!!from && !!until && from > until))
  const run = async () => {
    setBusy(true)
    const range = whole === 'range' ? { from: from || undefined, until: until || undefined } : {}
    const r = await act('data.export', { sections, dir: folder, ...range })
    if (r) setDone(r)
    setBusy(false)
  }
  return (
    <SettingsSection title={t('settings.data.export_title')} description={t('settings.data.export_hint')}>
      <SettingsRow
        label={t('settings.data.sections')}
        below={
          <div className="flex flex-wrap gap-x-4 gap-y-2" data-testid="data-sections">
            {DATA_SECTIONS.map((s) => (
              <label key={s} className="flex items-center gap-1.5 text-sub text-ink">
                <Checkbox checked={sections.includes(s)} onCheckedChange={(v) => toggle(s, v === true)} aria-label={t(`settings.data.section.${s}`)} />
                {t(`settings.data.section.${s}`)}
              </label>
            ))}
          </div>
        }
      />
      <SettingsRow
        label={t('settings.data.range')}
        hint={t('settings.data.range_hint')}
        below={
          whole === 'range' ? (
            <div className="flex flex-wrap items-center gap-2">
              <Input type="date" aria-label={t('settings.data.from')} className="w-40" value={from} onChange={(e) => setFrom(e.target.value)} />
              <span className="text-meta text-ink2">~</span>
              <Input type="date" aria-label={t('settings.data.until')} className="w-40" value={until} onChange={(e) => setUntil(e.target.value)} />
            </div>
          ) : undefined
        }
      >
        <Segmented
          aria-label={t('settings.data.range')}
          value={whole}
          onChange={setWhole}
          options={[
            { value: 'all', label: t('settings.data.range_all') },
            { value: 'range', label: t('settings.data.range_days') },
          ]}
        />
      </SettingsRow>
      <SettingsRow label={t('settings.data.export_to')} hint={t('settings.data.export_to_hint')} below={<FolderField id="data-export-dir" label={t('settings.data.export_to')} value={folder} onChange={setDir} />} />
      <SettingsRow
        label={done ? t('settings.data.exported', { records: done.records, days: done.days }) : undefined}
        hint={done ? <span className="font-mono break-all">{done.path}</span> : undefined}
      >
        {done && inTauri ? (
          <Button size="sm" variant="secondary" onClick={() => void revealPath(done.path)}>
            {t('settings.general.reveal')}
          </Button>
        ) : null}
        <Button variant="primary" disabled={busy || !sections.length || !folder.trim() || badRange} onClick={() => void run()} data-testid="data-export">
          <Download />
          {busy ? t('settings.data.exporting') : t('settings.data.export')}
        </Button>
      </SettingsRow>
    </SettingsSection>
  )
}

function ImportSection() {
  const t = useT()
  const [path, setPath] = React.useState('')
  const [mode, setMode] = React.useState<DataMode>('merge')
  const [preview, setPreview] = React.useState<DataTally | null>(null)
  const [result, setResult] = React.useState<DataTally | null>(null)
  const [error, setError] = React.useState<string | null>(null)
  const [busy, setBusy] = React.useState(false)
  const check = async (p = path, m = mode) => {
    if (!p.trim()) return
    setBusy(true)
    setResult(null)
    setError(null)
    try {
      setPreview(await call('data.import', { path: p.trim(), mode: m, dry_run: true }))
    } catch (e) {
      setPreview(null)
      setError(e instanceof Error ? e.message : String(e))
    }
    setBusy(false)
  }
  const pick = async () => {
    const dir = await pickFolder()
    if (!dir) return
    setPath(dir)
    await check(dir)
  }
  const run = async () => {
    setBusy(true)
    const r = await act('data.import', { path: path.trim(), mode })
    if (r) {
      setResult(r)
      setPreview(null)
    }
    setBusy(false)
  }
  const shown = result ?? preview
  return (
    <SettingsSection title={t('settings.data.import_title')} description={t('settings.data.import_hint')}>
      <SettingsRow
        label={t('settings.data.import_from')}
        hint={t('settings.data.import_from_hint')}
        below={
          <form
            className="flex min-w-0 items-center gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              void check()
            }}
          >
            <Input aria-label={t('settings.data.import_from')} className="min-w-0 flex-1 font-mono" value={path} spellCheck={false} onChange={(e) => setPath(e.target.value)} />
            {inTauri ? (
              <Button size="sm" variant="secondary" onClick={() => void pick()}>
                <FolderOpen />
                {t('settings.data.pick')}
              </Button>
            ) : null}
            <Button size="sm" type="submit" disabled={busy || !path.trim()} data-testid="data-check">
              {t('settings.data.check')}
            </Button>
          </form>
        }
      />
      {error ? (
        <SettingsBlock>
          <ErrorLine>{error}</ErrorLine>
        </SettingsBlock>
      ) : null}
      {shown ? <TallyView tally={shown} done={!!result} /> : null}
      <SettingsRow label={t('settings.data.mode')} hint={t(`settings.data.mode_hint.${mode}`)}>
        <Select
          aria-label={t('settings.data.mode')}
          value={mode}
          onValueChange={(v) => {
            setMode(v as DataMode)
            if (preview) void check(path, v as DataMode)
          }}
          options={MODES.map((m) => ({ value: m, label: t(`settings.data.mode_name.${m}`) }))}
        />
        <Button variant="primary" disabled={busy || !preview || nothingToDo(preview)} onClick={() => void run()} data-testid="data-import">
          <Upload />
          {busy && preview ? t('settings.data.importing') : t('settings.data.import')}
        </Button>
      </SettingsRow>
    </SettingsSection>
  )
}

const COLUMNS = ['created', 'updated', 'unchanged', 'conflicts', 'failed'] as const

function TallyView({ tally, done }: { tally: DataTally; done: boolean }) {
  const t = useT()
  const kinds = DATA_KINDS.filter((k) => tally.counts[k])
  const sum = totals(tally)
  return (
    <div className="flex flex-col gap-3 px-4 py-3" data-testid={done ? 'data-result' : 'data-preview'}>
      <div className="text-sub text-ink">
        {done ? t('settings.data.done', sum) : t('settings.data.would', sum)}
        {tally.invalid ? <span className="ml-2 text-danger">{t('settings.data.invalid', { n: tally.invalid })}</span> : null}
      </div>
      {kinds.length ? (
        <div className="overflow-x-auto rounded-lg border border-line">
          <table className="w-full text-sub">
            <thead>
              <tr className="text-left text-meta text-ink2">
                <th scope="col" className="px-3 py-1.5 font-medium">
                  {t('settings.data.kind_col')}
                </th>
                {COLUMNS.map((c) => (
                  <th key={c} scope="col" className="px-3 py-1.5 text-right font-medium">
                    {t(`settings.data.count.${c}`)}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {kinds.map((k) => (
                <tr key={k} data-kind={k} className="border-t border-line">
                  <td className="px-3 py-1.5 text-ink">{t(`settings.data.kind.${k}` as MsgKey)}</td>
                  {COLUMNS.map((c) => (
                    <td key={c} className={`px-3 py-1.5 text-right tabular-nums ${c === 'failed' && tally.counts[k]?.[c] ? 'text-danger' : 'text-ink'}`}>
                      {tally.counts[k]?.[c] ?? 0}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : null}
      <ProblemList title={t('settings.data.problems', { n: tally.problems.length })} items={tally.problems} tone="danger" />
      <ProblemList title={t('settings.data.warnings', { n: tally.warned })} items={tally.warnings} tone="warn" />
    </div>
  )
}

function ProblemList({ title, items, tone }: { title: string; items: DataProblem[]; tone: 'danger' | 'warn' }) {
  const [all, setAll] = React.useState(false)
  const t = useT()
  if (!items.length) return null
  const shown = all ? items : items.slice(0, PROBLEMS_SHOWN)
  return (
    <div className="flex flex-col gap-1" data-testid={`data-${tone}`}>
      <div className="text-meta text-ink2">{title}</div>
      <ul className="flex flex-col gap-1">
        {shown.map((p, i) => (
          <li key={`${p.id}-${i}`} className="flex min-w-0 items-baseline gap-2 text-meta">
            <Badge tone={tone}>{p.record}</Badge>
            <span className="shrink-0 font-mono text-ink2">{p.id}</span>
            <span className="min-w-0 text-ink">{p.reason}</span>
          </li>
        ))}
      </ul>
      {items.length > PROBLEMS_SHOWN && !all ? (
        <Button size="sm" variant="ghost" className="self-start" onClick={() => setAll(true)}>
          {t('settings.data.more', { n: items.length - PROBLEMS_SHOWN })}
        </Button>
      ) : null}
    </div>
  )
}

function AiSection() {
  const t = useT()
  const setup = useLatest('skillhub.setup', {}, { scopes: ['skillhub'] })
  const [dir, setDir] = React.useState('')
  const [made, setMade] = React.useState<string | null>(null)
  const ready = (setup.data?.agents ?? []).filter((a) => a.installed && (a.skill === 'installed' || a.skill === 'differs') && a.mcp === 'installed')
  const make = async () => {
    const r = await act('data.prepare', { dir: dir.trim() })
    if (r) setMade(r.path)
  }
  const prompt = t('settings.data.ai_prompt_text', { path: made ?? (dir.trim() || '…') })
  return (
    <SettingsSection title={t('settings.data.ai_title')} description={t('settings.data.ai_hint')}>
      <SettingsRow
        label={t('settings.data.ai_step1')}
        hint={ready.length ? t('settings.data.ai_ready', { n: ready.length }) : t('settings.data.ai_not_ready')}
      >
        <Button size="sm" variant="secondary" onClick={() => go(CLI_SETUP)}>
          {t('skillhub.setup_open')}
        </Button>
      </SettingsRow>
      <SettingsRow
        label={t('settings.data.ai_step2')}
        hint={made ? <span className="font-mono break-all">{made}</span> : t('settings.data.ai_step2_hint')}
        below={made ? undefined : <FolderField id="data-ai-dir" label={t('settings.data.ai_step2')} value={dir} onChange={setDir} />}
      >
        {made && inTauri ? (
          <Button size="sm" variant="secondary" onClick={() => void revealPath(made)}>
            {t('settings.general.reveal')}
          </Button>
        ) : (
          <Button size="sm" disabled={!dir.trim()} onClick={() => void make()} data-testid="data-prepare">
            <FolderPlus />
            {t('settings.data.ai_make')}
          </Button>
        )}
      </SettingsRow>
      <SettingsRow
        label={t('settings.data.ai_step3')}
        hint={t('settings.data.ai_step3_hint')}
        below={<p className="rounded-md border border-line bg-panel px-3 py-2 text-sub whitespace-pre-wrap text-ink" data-testid="data-prompt">{prompt}</p>}
      >
        <Button size="sm" variant="secondary" disabled={!made} onClick={() => void copyText(prompt)}>
          <Copy />
          {t('common.copy')}
        </Button>
      </SettingsRow>
      <SettingsRow label={t('settings.data.ai_step4')} hint={t('settings.data.ai_step4_hint')} />
    </SettingsSection>
  )
}
