// 설정 → 명령줄: 바로 돌리는 명령 모음. 나온 글은 아래쪽 패널(ToolsDock)에 보인다.
import { Button, Input } from '@tting-task-manager/ui'
import { Play, Search } from 'lucide-react'
import * as React from 'react'
import { useT } from '../../i18n'
import { CodeLine, CopyButton } from '../../parts/code-line'
import { useLogRunning } from '../../shell/console-log'
import { CLI_SETUP, go } from '../../shell/nav'
import { connectCommands, GROUPS } from './commands'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useRunCommand } from './ToolsDock'
import { useSettings } from './useSettings'

export function ToolsPage() {
  const t = useT()
  const [q, setQ] = React.useState('')
  const run = useRunCommand()
  const busy = useLogRunning()
  const port = useSettings().data?.ports.app
  const s = q.trim().toLowerCase()

  const runButton = (id: string, cmd: string, disabled: boolean) => (
    <Button size="sm" data-testid={`run-${id}`} disabled={disabled} onClick={() => run(cmd)}>
      <Play />
      {t('tools.run')}
    </Button>
  )

  return (
    <SettingsPage title={t('settings.menu.tools')} description={t('settings.menu_desc.tools')}>
      <SettingsSection
        title={t('tools.connect_title')}
        description={t('tools.connect_hint')}
        actions={
          <Button size="sm" onClick={() => go(CLI_SETUP)} data-testid="tools-setup">
            {t('skillhub.setup_open')}
          </Button>
        }
      >
        {connectCommands(port).map((c) => (
          <SettingsRow key={c.id} hint={t(`tools.connect_${c.id}`)} below={<CodeLine text={c.cmd} />}>
            {runButton(`connect_${c.id}`, c.cmd, !port)}
          </SettingsRow>
        ))}
      </SettingsSection>

      <Input icon={<Search />} value={q} onChange={(e) => setQ(e.target.value)} placeholder={t('settings.tools_search')} aria-label={t('settings.tools_search')} />
      {GROUPS.map((g) => {
        const cmds = g.cmds.filter((c) => !s || c.cmd.toLowerCase().includes(s) || t(`settings.cli_${c.id}`).toLowerCase().includes(s))
        if (!cmds.length) return null
        return (
          <SettingsSection key={g.id} title={t(`settings.cli_group_${g.id}`)}>
            {cmds.map((c) => (
              <SettingsRow key={c.id} label={<code className="block truncate font-mono text-meta">{c.cmd}</code>} hint={t(`settings.cli_${c.id}`)}>
                {runButton(c.id, c.cmd, busy)}
                <CopyButton text={c.cmd} />
              </SettingsRow>
            ))}
          </SettingsSection>
        )
      })}
    </SettingsPage>
  )
}
