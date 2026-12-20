// 설정 → 명령줄의 아래쪽 패널: 콘솔 로그와 터미널. 위쪽(children)은 따로 스크롤되고, 높이를 끌어 바꾸거나 접는다.
import {
  AlertDialog,
  Badge,
  Button,
  IconButton,
  Input,
  PaneHead,
  ResizeHandle,
  Split,
  SplitPanel,
  type SplitPanelHandle,
  StreamLog,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  toast,
  Tooltip,
} from '@tting-task-manager/ui'
import { ChevronDown, ChevronUp, Play, ScrollText, Square, SquareTerminal, Trash2 } from 'lucide-react'
import * as React from 'react'
import { hhmm, useT } from '../../i18n'
import { blankIn, isCli, isDangerous, parseCommand } from '../../shell/cli'
import { clearLog, isRunning, type LogRun, runInLog, stopLog, useLog, useLogRunning } from '../../shell/console-log'
import { closeTerminal, focusTerminal, mountTerminal, reopenTerminal, runInTerminal, themeTerminal, useTerminal } from '../../shell/terminal'
import { useTheme } from '../../shell/theme'

type Tab = 'log' | 'term'
const LIST_MIN = 160
const DOCK_HEIGHT = 300
const DOCK_MIN = 160
/** 접었을 때 남는 머리 (PaneHead 높이) */
const DOCK_HEAD = 40
const COMMAND_EXAMPLE = 'tting-task-manager health'

/** 화면을 옮겼다 돌아와도 보던 탭을 연다 */
let lastTab: Tab = 'log'

const RunContext = React.createContext<(cmd: string) => void>(() => {})
/** 명령 모음의 「실행」: `tting-task-manager` 는 콘솔 로그에서, 다른 프로그램은 터미널에서 돌린다. 적어 둔 비밀은 넘기지 않는다 */
export const useRunCommand = () => React.useContext(RunContext)

export function ToolsDock({ children }: { children: React.ReactNode }) {
  const t = useT()
  const panel = React.useRef<SplitPanelHandle>(null)
  const input = React.useRef<HTMLInputElement>(null)
  const [collapsed, setCollapsed] = React.useState(false)
  const [tab, setTab] = React.useState<Tab>(lastTab)
  const [line, setLine] = React.useState('')
  const [secret, setSecret] = React.useState('')
  const [ask, setAsk] = React.useState<{ cmd: string; stdin?: string } | null>(null)
  /** 채울 자리를 골라 둘 차례 */
  const [filled, setFilled] = React.useState(0)

  const show = (next: Tab) => {
    lastTab = next
    setTab(next)
    if (!panel.current?.isCollapsed()) return
    panel.current.expand()
    setCollapsed(false)
  }

  React.useLayoutEffect(() => {
    if (!filled) return
    input.current?.focus()
    input.current?.setSelectionRange(...(blankIn(input.current.value) ?? [0, 0]))
  }, [filled])

  const start = (cmd: string, stdin: string | undefined, confirmed: boolean) => {
    void runInLog(cmd, { stdin, confirmed })
    // 비밀은 한 번 쓰고 지운다
    if (stdin) setSecret('')
  }

  const submit = (raw: string, stdin?: string) => {
    const cmd = raw.trim()
    if (!cmd || isRunning()) return
    if (blankIn(cmd)) {
      setLine(cmd)
      setFilled((n) => n + 1)
    } else if (!parseCommand(cmd)) toast(t('tools.bad_line'), { level: 'warn' })
    else if (isDangerous(cmd)) setAsk({ cmd, stdin })
    else start(cmd, stdin, false)
  }

  const run = (cmd: string) => {
    const here = isCli(cmd)
    show(here ? 'log' : 'term')
    if (here) submit(cmd)
    else runInTerminal(cmd)
  }

  return (
    <RunContext.Provider value={run}>
      <Split orientation="vertical" className="flex-1" storageKey="tools-dock">
        <SplitPanel id="list" minSize={LIST_MIN}>
          {children}
        </SplitPanel>
        <ResizeHandle label={t('tools.resize')} />
        <SplitPanel
          id="dock"
          panelRef={panel}
          defaultSize={DOCK_HEIGHT}
          minSize={DOCK_MIN}
          collapsible
          collapsedSize={DOCK_HEAD}
          groupResizeBehavior="preserve-pixel-size"
          onResize={() => setCollapsed(panel.current?.isCollapsed() ?? false)}
        >
          <Tabs value={tab} onValueChange={(v) => show(v as Tab)} className="flex h-full flex-col overflow-hidden" data-testid="tools-dock" aria-label={t('tools.run_title')}>
            <PaneHead
              className="px-6"
              leading={
                <TabsList variant="segment" aria-label={t('tools.run_title')}>
                  <TabsTrigger value="log" onClick={() => show('log')}>
                    <ScrollText />
                    {t('tools.tab_log')}
                  </TabsTrigger>
                  <TabsTrigger value="term" onClick={() => (show('term'), focusTerminal())}>
                    <SquareTerminal />
                    {t('tools.tab_terminal')}
                  </TabsTrigger>
                </TabsList>
              }
              actions={
                <>
                  {tab === 'log' ? <LogActions /> : <TerminalActions />}
                  <IconButton
                    label={collapsed ? t('tools.expand') : t('tools.collapse')}
                    aria-expanded={!collapsed}
                    data-testid="dock-toggle"
                    onClick={() => (collapsed ? panel.current?.expand() : panel.current?.collapse())}
                  >
                    {collapsed ? <ChevronUp /> : <ChevronDown />}
                  </IconButton>
                </>
              }
            />
            <TabsContent value="log" inert={collapsed} className="flex min-h-0 flex-1 flex-col">
              <LogList />
              <div className="flex shrink-0 items-center gap-2 border-t border-line px-6 py-2">
                <Input
                  ref={input}
                  size="sm"
                  data-testid="cli-line"
                  className="font-mono"
                  value={line}
                  spellCheck={false}
                  autoComplete="off"
                  autoCapitalize="off"
                  aria-label={t('tools.command')}
                  placeholder={COMMAND_EXAMPLE}
                  onChange={(e) => setLine(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key !== 'Enter' || e.nativeEvent.isComposing) return
                    e.preventDefault()
                    submit(line, secret)
                  }}
                />
                {isDangerous(line) ? <Badge tone="danger">{t('tools.danger_badge')}</Badge> : null}
                <Tooltip content={t('tools.secret_hint')} side="top">
                  <div className="w-field-sm shrink-0">
                    <Input
                      size="sm"
                      type="password"
                      data-testid="cli-secret"
                      autoComplete="off"
                      value={secret}
                      aria-label={t('tools.secret')}
                      placeholder={t('tools.secret')}
                      onChange={(e) => setSecret(e.target.value)}
                    />
                  </div>
                </Tooltip>
                <SubmitButton disabled={!line.trim()} onClick={() => submit(line, secret)} />
              </div>
            </TabsContent>
            <TabsContent value="term" inert={collapsed} className="flex min-h-0 flex-1 flex-col">
              <TerminalPane />
            </TabsContent>
          </Tabs>
        </SplitPanel>
      </Split>
      <AlertDialog
        open={ask !== null}
        onOpenChange={(open) => !open && setAsk(null)}
        danger
        title={t('tools.danger_title')}
        description={t('tools.danger_body', { cmd: ask?.cmd ?? '' })}
        confirmLabel={t('tools.run')}
        cancelLabel={t('common.cancel')}
        onConfirm={() => ask && start(ask.cmd, ask.stdin, true)}
      />
    </RunContext.Provider>
  )
}

function SubmitButton({ disabled, onClick }: { disabled: boolean; onClick: () => void }) {
  const t = useT()
  const busy = useLogRunning()
  return (
    <Button size="sm" variant="primary" data-testid="cli-run" disabled={disabled || busy} onClick={onClick}>
      <Play />
      {t('tools.run')}
    </Button>
  )
}

function LogList() {
  const t = useT()
  const { runs, trimmed } = useLog()
  const status = (r: LogRun) => {
    if (r.running) return null
    if (r.error) return t('tools.failed', { message: r.error })
    return r.cancelled ? t('tools.cancelled') : t('tools.exited', { code: r.code ?? '—' })
  }
  return (
    <StreamLog
      className="min-h-0 flex-1 px-6 py-2"
      label={t('tools.output_label')}
      runningLabel={t('tools.running')}
      empty={t('tools.output_empty')}
      notice={trimmed ? t('tools.log_trimmed') : undefined}
      entries={runs.map((r) => ({ id: String(r.id), command: r.command, time: hhmm(r.at), lines: r.lines, tone: r.running ? undefined : r.cancelled ? 'idle' : r.code === 0 ? 'ok' : 'danger', status: status(r) }))}
    />
  )
}

function LogActions() {
  const t = useT()
  const { runs } = useLog()
  const busy = useLogRunning()
  return (
    <>
      {busy ? (
        <Button size="sm" data-testid="cli-stop" onClick={stopLog}>
          <Square />
          {t('tools.stop')}
        </Button>
      ) : null}
      <IconButton label={t('tools.clear')} data-testid="cli-clear" disabled={!runs.some((r) => !r.running)} onClick={clearLog}>
        <Trash2 />
      </IconButton>
    </>
  )
}

function TerminalActions() {
  const t = useT()
  const { phase, code } = useTerminal()
  if (phase === 'ended')
    return (
      <>
        <span role="status" className="text-meta text-ink2">
          {t('tools.terminal_ended', { code: code ?? '—' })}
        </span>
        <Button size="sm" data-testid="term-reopen" onClick={reopenTerminal}>
          {t('tools.terminal_reopen')}
        </Button>
      </>
    )
  return (
    <IconButton label={t('tools.terminal_close')} data-testid="term-close" disabled={phase !== 'running'} onClick={closeTerminal}>
      <Square />
    </IconButton>
  )
}

function TerminalPane() {
  const ref = React.useRef<HTMLDivElement>(null)
  const { theme } = useTheme()
  React.useEffect(() => mountTerminal(ref.current!), [])
  React.useEffect(themeTerminal, [theme])
  return (
    <div
      ref={ref}
      data-testid="terminal"
      className="min-h-0 flex-1 overflow-hidden px-6 py-2"
      // Esc · Ctrl+K 는 셸의 프로그램이 쓴다. 앱 단축키는 ⌘ 로만 받는다
      onKeyDown={(e) => !e.metaKey && e.stopPropagation()}
    />
  )
}
