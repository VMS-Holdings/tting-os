// 보기 자리에서 같은 자리를 노리는 보기 고르기 (04 §5-2)
import { Button, Menu, MenuContent, MenuLabel, MenuRadioGroup, MenuRadioItem, MenuTrigger } from '@tting-os/ui'
import { ChevronDown } from 'lucide-react'
import * as React from 'react'
import { useT } from '../i18n'
import { slotTabs } from '../screens/plugins/model'
import { act } from '../shell/data'

/** 같은 자리를 노리는 보기가 있으면 고르는 메뉴. 고르기 전에는 원래 보기가 남는다 */
export function ViewChooser({ slot, rows, onDone }: { slot: string; rows: ReturnType<typeof slotTabs>; onDone: () => void }) {
  const t = useT()
  const choose = async (base: string, use: string) => {
    if ((await act('plugins.choose_view', { slot, view: base, use: use === base ? null : use })) !== undefined) onDone()
  }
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
            <MenuRadioGroup value={r.tab.key} onValueChange={(v) => void choose(r.base.key, v)}>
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

