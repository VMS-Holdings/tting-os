// 설정 → Tools: `tting-os` CLI 를 바로 실행 (셸 없이 · 실시간 출력 · 가린 비밀 stdin · 위험 명령 확인) + 명령 모음
import { AlertDialog, Badge, Banner, Button, Card, CardBody, CardHeader, Field, IconButton, Input, type StreamLine, StreamOutput } from '@tting-os/ui'
import { CornerDownLeft, Play, Search, Square, Trash2 } from 'lucide-react'
import * as React from 'react'
import { errorText, fixtureMode, inTauri } from '../../api'
import { hhmm, type MsgKey, useT } from '../../i18n'
import { type CliRun, isDangerous, runCli } from '../../shell/cli'
import { CodeLine, CopyButton } from './common'

const COMMAND_EXAMPLE = 'tting-os kg health'

/** apps/cli 의 명령 (설명은 i18n settings.cli_<id>) */
const GROUPS: { id: string; cmds: { id: string; cmd: string }[] }[] = [
  {
    id: 'basic',
    cmds: [
      { id: 'status', cmd: 'tting-os status' },
      { id: 'doctor', cmd: 'tting-os doctor' },
      { id: 'api', cmd: "tting-os api app.today '{}'" },
    ],
  },
  {
    id: 'work',
    cmds: [
      { id: 'work_overview', cmd: 'tting-os work overview' },
      { id: 'work_inspect', cmd: `tting-os work inspect '{"run":"<id>"}'` },
      {
        id: 'work_engine',
        cmd: `tting-os work engine '{"model":"agy:gemini-4-neon-high"}'`,
      },
      { id: 'work_handoff', cmd: `tting-os work handoff '{"run":"<id>"}'` },
    ],
  },
  {
    id: 'kg',
    cmds: [
      { id: 'kg_sync', cmd: 'tting-os kg sync --embed' },
      { id: 'kg_health', cmd: 'tting-os kg health' },
      { id: 'kg_reaccumulate', cmd: 'tting-os kg reaccumulate' },
      { id: 'kg_neo4j_sync', cmd: 'tting-os kg neo4j-sync' },
      { id: 'kg_lineage', cmd: 'tting-os kg lineage "<query>" --hops 2' },
      { id: 'kg_rebuild', cmd: 'tting-os kg rebuild' },
    ],
  },
  {
    id: 'vault',
    cmds: [
      { id: 'vault_list', cmd: 'tting-os vault list' },
      { id: 'vault_sync', cmd: 'tting-os vault sync <name>' },
      { id: 'vault_check', cmd: 'tting-os vault check <name>' },
      { id: 'vault_status', cmd: 'tting-os vault status' },
      { id: 'vault_import_git', cmd: 'tting-os vault import-git <name>' },
    ],
  },
  {
    id: 'plugins',
    cmds: [
      { id: 'plugins_list', cmd: 'tting-os plugins list' },
      { id: 'plugins_install', cmd: 'tting-os plugins install <id>' },
      {
        id: 'plugins_configure',
        cmd: `tting-os plugins configure <id> <key> '"value"'`,
      },
    ],
  },
  {
    id: 'eval',
    cmds: [
      { id: 'eval_run', cmd: 'tting-os eval run' },
      { id: 'eval_compare', cmd: 'tting-os eval compare' },
    ],
  },
]

/** 바깥 에이전트용 MCP(`/mcp/connect`) 등록 명령 (설명은 i18n tools.connect_<id>) */
const CONNECT: { id: 'http' | 'stdio'; cmd: string }[] = [
  {
    id: 'http',
    cmd: 'claude mcp add --scope user --transport http tting-os-connect http://127.0.0.1:7990/mcp/connect',
  },
  {
    id: 'stdio',
    cmd: 'claude mcp add --scope user tting-os-connect -- tting-os mcp',
  },
]

// 데스크톱 메인에 cli_run 명령이 아직 없어(b07 §2 cli.rs) 실행 칸은 고정 자료 모드에서만 보인다
const runner = fixtureMode && !inTauri

export function ToolsTab(_: { active: boolean }) {
  const t = useT()
  const [q, setQ] = React.useState('')
  const [line, setLine] = React.useState('tting-os --version')
  const [secret, setSecret] = React.useState('')
  const [lines, setLines] = React.useState<StreamLine[]>([])
  const [ran, setRan] = React.useState<string | null>(null)
  const [running, setRunning] = React.useState(false)
  const [exit, setExit] = React.useState<{ code: number | null; cancelled: boolean } | undefined>()
  const [confirm, setConfirm] = React.useState(false)
  const runRef = React.useRef<CliRun | null>(null)
  const inputRef = React.useRef<HTMLInputElement>(null)
  const danger = isDangerous(line)

  // 떠나면 도는 명령은 멈춘다
  React.useEffect(() => () => runRef.current?.cancel(), [])

  const start = async (confirmed: boolean) => {
    const cmd = line.trim()
    if (!cmd || running) return
    if (isDangerous(cmd) && !confirmed) {
      setConfirm(true)
      return
    }
    setRan(cmd)
    setExit(undefined)
    setLines([
      {
        stream: 'info',
        text: t('tools.started', { time: hhmm(new Date().toISOString()) }),
      },
    ])
    setRunning(true)
    try {
      runRef.current = await runCli({ line: cmd, stdin: secret, confirmed }, (e) => {
        if (e.kind === 'line') setLines((l) => [...l, { stream: e.stream, text: e.text }])
        else {
          setRunning(false)
          setExit({ code: e.code, cancelled: e.cancelled })
          setLines((l) => [
            ...l,
            {
              stream: 'info',
              text: e.cancelled ? t('tools.cancelled') : t('tools.exited', { code: e.code ?? '—' }),
            },
          ])
          runRef.current = null
        }
      })
      // 비밀은 한 번 쓰고 지운다
      setSecret('')
    } catch (err) {
      setRunning(false)
      setExit({ code: null, cancelled: false })
      setLines((l) => [...l, { stream: 'err', text: t('tools.failed', { message: errorText(err) }) }])
    }
  }

  const use = (cmd: string) => {
    setLine(cmd)
    inputRef.current?.focus()
  }

  const s = q.trim().toLowerCase()
  return (
    <div className="flex flex-col gap-4">
      {runner ? (
        <>
          <Card data-testid="cli-runner">
            <CardHeader title={t('tools.run_title')} description={t('tools.run_hint')} />
            <CardBody className="flex flex-col gap-3">
              <Banner tone="info">{t('tools.fixture_note')}</Banner>
              <div className="grid grid-cols-[minmax(0,1fr)_var(--spacing-field-sm)] gap-3">
                <Field label={t('tools.command')} htmlFor="cli-line">
                  <Input
                    ref={inputRef}
                    id="cli-line"
                    data-testid="cli-line"
                    className="font-mono"
                    value={line}
                    spellCheck={false}
                    autoComplete="off"
                    onChange={(e) => setLine(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                        e.preventDefault()
                        void start(false)
                      }
                    }}
                    placeholder={COMMAND_EXAMPLE}
                  />
                </Field>
                <Field label={t('tools.secret')} htmlFor="cli-secret" hint={t('tools.secret_hint')}>
                  <Input
                    id="cli-secret"
                    data-testid="cli-secret"
                    type="password"
                    autoComplete="off"
                    value={secret}
                    onChange={(e) => setSecret(e.target.value)}
                  />
                </Field>
              </div>
              <div className="flex items-center gap-2">
                {running ? (
                  <Button size="sm" data-testid="cli-cancel" onClick={() => runRef.current?.cancel()}>
                    <Square />
                    {t('tools.cancel')}
                  </Button>
                ) : (
                  <Button size="sm" variant="primary" data-testid="cli-run" disabled={!line.trim()} onClick={() => void start(false)}>
                    <Play />
                    {t('tools.run')}
                    <CornerDownLeft className="opacity-60" />
                  </Button>
                )}
                <Button size="sm" variant="ghost" disabled={running || !lines.length} onClick={() => (setLines([]), setRan(null), setExit(undefined))}>
                  <Trash2 />
                  {t('tools.clear')}
                </Button>
                {danger ? <Badge tone="danger">{t('tools.danger_badge')}</Badge> : null}
              </div>
              <StreamOutput
                command={ran ?? line}
                lines={lines}
                running={running}
                exitCode={exit ? exit.code : undefined}
                status={exit?.cancelled ? t('tools.cancelled') : undefined}
                empty={t('tools.output_empty')}
                label={t('tools.output_label')}
              />
            </CardBody>
          </Card>
          <AlertDialog
            open={confirm}
            onOpenChange={setConfirm}
            danger
            title={t('tools.danger_title')}
            description={t('tools.danger_body', { cmd: line.trim() })}
            confirmLabel={t('tools.run')}
            cancelLabel={t('common.cancel')}
            onConfirm={() => void start(true)}
          />
        </>
      ) : null}

      <Card data-testid="mcp-connect">
        <CardHeader title={t('tools.connect_title')} description={t('tools.connect_hint')} />
        <CardBody className="flex flex-col gap-3">
          {CONNECT.map((c) => (
            <div key={c.id} className="flex flex-col gap-1">
              <div className="text-meta text-ink2">{t(`tools.connect_${c.id}`)}</div>
              <CodeLine text={c.cmd} />
            </div>
          ))}
        </CardBody>
      </Card>

      <Banner tone="info">{t('settings.tools_hint')}</Banner>
      <Input
        icon={<Search />}
        value={q}
        onChange={(e) => setQ(e.target.value)}
        placeholder={t('settings.tools_search')}
        aria-label={t('settings.tools_search')}
      />
      {GROUPS.map((g) => {
        const cmds = g.cmds.filter(
          (c) =>
            !s ||
            c.cmd.toLowerCase().includes(s) ||
            t(`settings.cli_${c.id}` as MsgKey)
              .toLowerCase()
              .includes(s),
        )
        if (!cmds.length) return null
        return (
          <Card key={g.id}>
            <CardHeader title={t(`settings.cli_group_${g.id}` as MsgKey)} />
            <CardBody className="flex flex-col">
              {cmds.map((c) => (
                <div key={c.id} className="flex items-center gap-3 border-t border-line py-2 first:border-t-0">
                  <div className="min-w-0 flex-1">
                    <code className="block truncate font-mono text-meta text-ink">{c.cmd}</code>
                    <div className="mt-0.5 text-meta text-ink2">{t(`settings.cli_${c.id}` as MsgKey)}</div>
                  </div>
                  {isDangerous(c.cmd) ? <Badge tone="danger">{t('tools.danger_badge')}</Badge> : null}
                  {runner && c.cmd.startsWith('tting-os ') ? (
                    <IconButton size="sm" label={t('tools.use_command')} onClick={() => use(c.cmd)}>
                      <CornerDownLeft />
                    </IconButton>
                  ) : null}
                  <CopyButton text={c.cmd} />
                </div>
              ))}
            </CardBody>
          </Card>
        )
      })}
    </div>
  )
}
