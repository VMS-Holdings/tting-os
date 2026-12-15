// 보기 자리에서 같은 자리를 노리는 보기 고르기 (04 §5-2)
import { Button, Menu, MenuContent, MenuLabel, MenuRadioGroup, MenuRadioItem, MenuTrigger } from '@tting-os/ui'
import { ChevronDown } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import type { PluginView } from '../api-types'
import type { slotTabs } from '../screens/plugins/model'

type Candidate = Pick<PluginView, 'key' | 'label' | 'plugin' | 'builtin'>
export interface SlotChoice {
  base: Candidate
  /** 지금 쓰는 보기의 key */
  used: string
  candidates: Candidate[]
}

const plain = ({ key, label, plugin, builtin }: PluginView): Candidate => ({ key, label, plugin, builtin })
export const slotChoices = (tabs: ReturnType<typeof slotTabs>): SlotChoice[] =>
  tabs.filter((x) => x.candidates.length > 0).map((x) => ({ base: plain(x.base), used: x.tab.key, candidates: x.candidates.map(plain) }))

/** 같은 자리를 노리는 보기가 있으면 고르는 메뉴. 고르기 전에는 원래 보기가 남는다 */
export function ViewChooser({ rows, onChoose }: { rows: SlotChoice[]; onChoose: (base: string, use: string) => void }) {
  const t = useT()
  return (
    <Menu>
      <MenuTrigger asChild>
        <Button size="sm" variant="ghost" aria-label={t('plugins.view.choose')} data-testid="view-chooser">
          <ChevronDown />
        </Button>
      </MenuTrigger>
      <MenuContent>
        {rows.map((r) => (
          <React.Fragment key={r.base.key}>
            <MenuLabel>{t('plugins.view.choose_for', { name: r.base.label })}</MenuLabel>
            <MenuRadioGroup value={r.used} onValueChange={(v) => onChoose(r.base.key, v)}>
              {[r.base, ...r.candidates].map((c) => (
                <MenuRadioItem key={c.key} value={c.key}>
                  {c.builtin ? t('plugins.view.original', { name: c.label }) : t('plugins.view.from', { name: c.label, plugin: c.plugin })}
                </MenuRadioItem>
              ))}
            </MenuRadioGroup>
          </React.Fragment>
        ))}
      </MenuContent>
    </Menu>
  )
}

