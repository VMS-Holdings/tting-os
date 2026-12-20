// 내장 window 화면(Today · People …)의 보기 자리 `<화면>.view`. 내장 보기도 플러그인 칸으로 그린다 (04 §5-2)
import { EmptyState, ErrorLine, SkeletonList } from '@tting-task-manager/ui'
import { Puzzle } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import type { PluginView } from '../../api-types'
import { useT } from '../../i18n'
import { PluginFrame } from '../../parts/plugin-frame'
import { Screen, ScreenLoading, TaskScreen } from '../../parts/screen'
import { type SlotViews, type SlotViewsApi, SlotViewsContext } from '../../parts/slot-views'
import { slotChoices } from '../../parts/view-chooser'
import { act, useLatest } from '../../shell/data'
import type { Route, ScreenProps } from '../../shell/nav'
import { useWorkspace } from '../../shell/workspace'
import { slotTabs } from './model'

const pickedKey = (slot: string) => `tting-task-manager.view.${slot}`

function storedPick(slot: string): string | null {
  try {
    return localStorage.getItem(pickedKey(slot))
  } catch {
    return null
  }
}

export function ScreenSlot({ slot, route, active }: ScreenProps & { slot: string }) {
  const t = useT()
  const views = useLatest('plugins.views', { slot }, { active, scopes: ['plugins'] })
  const tabs = React.useMemo(() => slotTabs(views.data), [views.data])
  const [picked, setPicked] = React.useState<string | null>(() => storedPick(slot))
  const pick = (key: string) => {
    setPicked(key)
    try {
      localStorage.setItem(pickedKey(slot), key)
    } catch {
      /* 이번 실행에만 쓴다 */
    }
  }

  const view = tabs.find((x) => x.tab.key === picked || x.base.key === picked)?.tab ?? tabs[0]?.tab
  const workspace = useWorkspace()
  // 보기가 둘 이상이거나 원래 보기를 바꿀 수 있을 때만 제목 줄에 전환이 생긴다
  const switcher = React.useMemo<SlotViews | null>(() => {
    const choices = slotChoices(tabs)
    if (!view || (tabs.length < 2 && !choices.length)) return null
    return { name: tabs[0]!.base.label, value: view.key, options: tabs.map((x) => ({ value: x.tab.key, label: x.tab.label })), choices }
  }, [tabs, view?.key])
  const context = React.useMemo(() => ({ workspace, views: view?.builtin ? switcher : null }), [workspace, switcher, view?.builtin])
  const api: SlotViewsApi | null = switcher && {
    views: switcher,
    pick,
    choose: (base, use) => void act('plugins.choose_view', { slot, view: base, use: use === base ? null : use }).then((r) => r !== undefined && views.reload()),
  }

  if (views.error)
    return (
      <div className="px-screen-x py-4">
        <ErrorLine onRetry={views.reload} retryLabel={t('common.retry')}>
          {t('common.load_failed')}: {views.error}
        </ErrorLine>
      </div>
    )
  if (!views.data) return <ScreenLoading />
  if (!view) return <EmptyState icon={<Puzzle />} title={t('plugins.view.none')} />
  const frame = <SlotFrame view={view} route={route} active={active} context={context} slotViews={api} />
  const Frame = route.screen === 'today' ? TaskScreen : Screen

  return (
    <div className="flex h-full min-h-0 flex-col" data-slot={slot}>
      {view.builtin ? (
        frame
      ) : (
        // 플러그인 보기에는 제목 줄이 없다: 셸이 그 화면의 제목 줄을 그린다
        <SlotViewsContext value={api}>
          <Frame title={tabs[0]!.base.label}>{frame}</Frame>
        </SlotViewsContext>
      )}
    </div>
  )
}

function SlotFrame({ view, route, active, context, slotViews }: { view: PluginView; route: Route; active: boolean; context: Record<string, unknown>; slotViews: SlotViewsApi | null }) {
  const t = useT()
  const frame = useLatest('plugins.frame', { id: view.plugin, view: view.id }, { active, scopes: ['plugins', 'settings'] })
  if (frame.error)
    return (
      <div className="px-screen-x py-4">
        <ErrorLine onRetry={frame.reload} retryLabel={t('common.retry')}>
          {frame.error}
        </ErrorLine>
      </div>
    )
  // 내장 보기는 제목 줄까지 칸 안에 있다. 칸이 뜨기 전에는 셸이 제목 줄 자리까지 그려 둔다
  if (!frame.data) return view.builtin ? <ScreenLoading /> : <SkeletonList className="px-screen-x py-4" rows={6} />
  if (fixtureMode && !frame.data.builtin) return <EmptyState icon={<Puzzle />} title={view.label} description={t('plugins.frame_fixture')} />
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-plugin-view={view.key}>
      <PluginFrame
        key={frame.data.id}
        info={frame.data}
        active={active}
        route={route}
        context={context}
        label={view.label}
        ownDrops={frame.data.builtin}
        slotViews={slotViews}
        cover={frame.data.builtin ? <ScreenLoading /> : undefined}
      />
    </div>
  )
}

/** 화면 등록표에 놓는 보기 자리 화면 */
export const slotScreen = (slot: string) =>
  function SlotScreen(p: ScreenProps) {
    return <ScreenSlot slot={slot} {...p} />
  }
