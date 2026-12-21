import * as React from 'react'
import { Button, ErrorLine, IconButton, Input, Kbd, Switch } from '@tting-task-manager/ui'
import { X } from 'lucide-react'
import { quickShortcut, quickShortcutPause, shell } from '../../api'
import type { SettingsView } from '../../api-types'
import { useT } from '../../i18n'
import { act } from '../../shell/data'
import { keycaps, shortcutOf } from '../../shell/hotkey'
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
        <QuickChatRow data={data} busy={busy} set={set} />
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

const QUICK_CHAT = 'shortcuts.quick_chat'

/** 빠른 대화를 여는 전역 단축키: 켜고 끄기 · 눌러서 바꾸기 · 걸지 못했으면 그 사실 */
function QuickChatRow({ data, busy, set }: { data: SettingsView; busy: boolean; set: (path: string, value: unknown) => Promise<unknown> }) {
  const t = useT()
  const { quick_chat: value, quick_chat_default: preset } = data.shortcuts
  const [listening, setListening] = React.useState(false)
  const [failed, setFailed] = React.useState(false)
  const check = React.useCallback(() => void quickShortcut(value).then((s) => setFailed(!!s.shortcut && !s.registered)), [value])
  React.useEffect(check, [check])
  const save = React.useRef(set)
  save.current = set

  React.useEffect(() => {
    if (!listening) return
    void quickShortcutPause()
    const stop = () => setListening(false)
    // 고른 뒤 저장하는 동안 누른 키는 원래대로 쓴다
    let picked = false
    const onKey = (e: KeyboardEvent) => {
      if (picked) return
      e.preventDefault()
      e.stopPropagation()
      if (e.code === 'Escape') return stop()
      const keys = shortcutOf(e)
      if (!keys) return
      picked = true
      void save.current(QUICK_CHAT, keys).then(stop)
    }
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('blur', stop)
    return () => {
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('blur', stop)
      check()
    }
  }, [listening, check])

  // macOS 는 두 앱이 같은 단축키를 걸어도 모두 받아 준다. 겹침을 알 수 없어 미리 적어 둔다
  const mac = data.platform.startsWith('macos')
  const keys = keycaps(value, mac)
  return (
    <SettingsRow
      data-testid="quick-chat"
      htmlFor="quick-chat"
      label={t('settings.general.quick_chat')}
      hint={[t('settings.general.quick_chat_hint', { screen: t('shell.nav_chats') }), mac ? t('settings.general.quick_chat_shared') : ''].join(' ')}
      below={failed && !listening ? <ErrorLine>{t('settings.general.quick_chat_failed', { keys: keys.join(' ') })}</ErrorLine> : undefined}
    >
      {value ? (
        <>
          <span data-testid="quick-chat-keys" className="flex items-center gap-1 text-meta text-ink">
            {listening ? t('settings.general.quick_chat_press') : keys.map((k) => <Kbd key={k}>{k}</Kbd>)}
          </span>
          <Button size="sm" variant="secondary" disabled={busy} aria-label={listening ? undefined : t('settings.general.quick_chat_change')} onClick={() => setListening((l) => !l)}>
            {t(listening ? 'common.cancel' : 'settings.general.quick_chat_change_button')}
          </Button>
        </>
      ) : null}
      <Switch id="quick-chat" checked={!!value} disabled={busy} onCheckedChange={(v) => void set(QUICK_CHAT, v ? preset : '')} />
    </SettingsRow>
  )
}
