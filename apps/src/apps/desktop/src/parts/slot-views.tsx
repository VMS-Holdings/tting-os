// 플러그인이 화면에 보기를 더하면 제목 줄에 생기는 전환. 셸과 내장 화면 칸이 같은 모양으로 그린다.
// 내장 화면은 칸(iframe) 안에서 제목 줄을 그리므로, 셸이 보기 목록을 `context.views` 로 주고 칸은 고른 것을 셸에 알린다.
import { Segmented } from '@tting-task-manager/ui'
import * as React from 'react'
import { useT } from '../i18n'
import { type SlotChoice, ViewChooser } from './view-chooser'

export interface SlotViews {
  /** 원래 보기의 이름 (읽어 주는 말) */
  name: string
  value: string
  options: { value: string; label: string }[]
  /** 원래 보기를 바꾸려는 플러그인 보기가 있는 자리 */
  choices: SlotChoice[]
}

export interface SlotViewsApi {
  views: SlotViews
  pick: (key: string) => void
  choose: (base: string, use: string) => void
}

export const SlotViewsContext = React.createContext<SlotViewsApi | null>(null)

export function ViewSwitch() {
  const t = useT()
  const api = React.useContext(SlotViewsContext)
  if (!api) return null
  const { views, pick, choose } = api
  return (
    <div data-slot-views className="flex shrink-0 items-center gap-1.5">
      {views.options.length > 1 ? <Segmented<string> aria-label={t('plugins.view.choose_for', { name: views.name })} value={views.value} onChange={pick} options={views.options} /> : null}
      {views.choices.length ? <ViewChooser rows={views.choices} onChoose={choose} /> : null}
    </div>
  )
}
