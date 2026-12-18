// 설정 → AI 비서: persona(이름 · 성격과 말투)와 부르기.
import { Button, Input, Select, Textarea } from '@tting-os/ui'
import * as React from 'react'
import { useT } from '../../i18n'
import { summon } from '../../shell/assistant-state'
import { SettingsPage, SettingsRow, SettingsSection } from './parts'
import { useSetter } from './useSettings'

const SECONDS = [1, 2, 3, 4, 5]

export function AssistantPage() {
  const t = useT()
  const { data, busy, set } = useSetter()
  if (!data) return null
  const a = data.assistant
  const key = data.platform.startsWith('macos') ? '⌘' : 'Ctrl'
  return (
    <SettingsPage title={t('settings.menu.assistant')} description={t('assistant.page_description', { key })}>
      <SettingsSection title={t('assistant.persona')}>
        <SettingsRow htmlFor="assistant-name" label={t('assistant.name')} hint={t('assistant.name_hint')}>
          <Saved value={a.name ?? ''} onSave={(v) => set('assistant.name', v)}>
            {(p) => <Input id="assistant-name" className="w-48" maxLength={40} placeholder={t('assistant.default_name')} disabled={busy} {...p} />}
          </Saved>
        </SettingsRow>
        <SettingsRow
          htmlFor="assistant-tone"
          label={t('assistant.tone')}
          hint={t('assistant.tone_hint')}
          below={
            <Saved value={a.persona ?? ''} onSave={(v) => set('assistant.persona', v)}>
              {(p) => <Textarea id="assistant-tone" rows={3} placeholder={t('assistant.tone_placeholder')} disabled={busy} {...p} />}
            </Saved>
          }
        />
      </SettingsSection>
      <SettingsSection title={t('assistant.calling')}>
        <SettingsRow label={t('assistant.show_after')} hint={t('assistant.show_after_hint', { key })}>
          <Select
            className="w-24"
            aria-label={t('assistant.show_after')}
            value={String(a.hold.show_ms)}
            onValueChange={(v) => void set('assistant.hold.show_ms', Number(v))}
            options={SECONDS.map((n) => ({ value: String(n * 1000), label: t('assistant.seconds', { n }) }))}
          />
        </SettingsRow>
        <SettingsRow label={t('assistant.try')} hint={t('assistant.try_hint')}>
          <Button size="sm" variant="secondary" data-testid="assistant-try" onClick={summon}>
            {t('assistant.try_button')}
          </Button>
        </SettingsRow>
      </SettingsSection>
    </SettingsPage>
  )
}

/** 글 칸 하나: 쓰는 동안은 화면에만 두고, 칸을 떠날 때 바뀌었으면 저장한다 */
function Saved({ value, onSave, children }: { value: string; onSave: (v: string) => Promise<unknown>; children: (p: { value: string; onChange: (e: React.ChangeEvent<HTMLInputElement | HTMLTextAreaElement>) => void; onBlur: () => void }) => React.ReactNode }) {
  const [text, setText] = React.useState(value)
  React.useEffect(() => setText(value), [value])
  return children({
    value: text,
    onChange: (e) => setText(e.target.value),
    onBlur: () => {
      if (text.trim() !== value) void onSave(text)
    },
  })
}
