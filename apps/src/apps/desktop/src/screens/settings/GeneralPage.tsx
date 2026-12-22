import * as React from 'react'
import { Button, IconButton, Input, Switch } from '@tting-task-manager/ui'
import { X } from 'lucide-react'
import { shell } from '../../api'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import { startTutorial } from '../../shell/tour'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

export function GeneralPage() {
  const t = useT()
  const { data, busy, set } = useSetter()
  const [switching, setSwitching] = React.useState(false)
  if (!data) return null
  const setAutostart = async (on: boolean) => {
    setSwitching(true)
    if (await act(shell('autostart_set', { on }).then(() => true))) await set('autostart', on)
    setSwitching(false)
  }
  return (
    <SettingsPage title={t('settings.menu.general')} description={t('settings.general.description')}>
      <SettingsSection>
        <SettingsRow htmlFor="autostart" label={t('settings.general.autostart')} hint={t('settings.general.autostart_hint')}>
          <Switch id="autostart" checked={data.autostart} disabled={busy || switching} onCheckedChange={(v) => void setAutostart(v)} />
        </SettingsRow>
        <SettingsRow label={t('settings.general.data_folder')} hint={t('settings.general.data_folder_hint')}>
          <Button size="sm" variant="secondary" onClick={() => void act(shell('reveal_path', { path: data.paths.home }))}>
            {t('settings.general.reveal')}
          </Button>
        </SettingsRow>
        <SettingsRow htmlFor="usage-share" label={t('settings.general.usage')} hint={t('settings.general.usage_hint')}>
          <Switch id="usage-share" checked={data.telemetry.usage === true} disabled={busy} onCheckedChange={(v) => void set('telemetry.usage', v)} />
        </SettingsRow>
        <SettingsRow label={t('settings.general.tour')} hint={t('settings.general.tour_hint')}>
          <Button size="sm" variant="secondary" onClick={startTutorial}>
            {t('shell.tour_replay')}
          </Button>
        </SettingsRow>
        <SkipIssuesRow />
      </SettingsSection>
    </SettingsPage>
  )
}

/** 지식을 뽑지 않을 이슈: 제목 · 프로젝트 · 저장소 이름에 든 말로 고른다 */
function SkipIssuesRow() {
  const t = useT()
  const { data, busy, set } = useSetter()
  const [word, setWord] = React.useState('')
  const words = data?.knowledge.skip_issues ?? []
  const save = (next: string[]) => set('knowledge.skip_issues', next)
  const add = async (e: React.FormEvent) => {
    e.preventDefault()
    if (word.trim() && (await save([...words, word]))) setWord('')
  }
  return (
    <SettingsRow
      data-testid="skip-issues"
      htmlFor="skip-issue"
      label={t('settings.skip_issues')}
      hint={t('settings.skip_issues_hint')}
      below={
        <div className="flex flex-col gap-2">
          {words.length ? (
            <ul className="flex flex-wrap gap-1.5">
              {words.map((w) => (
                <li key={w} className="flex h-7 min-w-0 items-center gap-0.5 rounded-sm border border-line pl-2.5 text-meta text-ink">
                  <span className="truncate">{w}</span>
                  <IconButton size="sm" disabled={busy} label={t('settings.skip_issues_remove', { word: w })} onClick={() => void save(words.filter((x) => x !== w))}>
                    <X />
                  </IconButton>
                </li>
              ))}
            </ul>
          ) : null}
          <form onSubmit={(e) => void add(e)} className="flex items-center gap-2">
            <Input id="skip-issue" value={word} onChange={(e) => setWord(e.target.value)} placeholder={t('settings.skip_issues_placeholder')} />
            <Button type="submit" disabled={busy || !word.trim()}>
              {t('common.add')}
            </Button>
          </form>
        </div>
      }
    />
  )
}
