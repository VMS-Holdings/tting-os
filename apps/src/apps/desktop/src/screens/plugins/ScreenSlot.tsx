// 내장 window 화면(Today · People …)의 보기 자리 `<화면>.view`. 내장 보기도 플러그인 칸으로 그린다 (04 §5-2)
import { EmptyState, ErrorLine, Segmented, SkeletonList } from '@tting-os/ui'
import { Puzzle } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import type { PluginView } from '../../api-types'
import { useT } from '../../i18n'
import { PluginFrame } from '../../parts/plugin-frame'
import { ViewChooser } from '../../parts/view-chooser'
import { useLatest } from '../../shell/data'
import type { Route, ScreenProps } from '../../shell/nav'
import { useWorkspace } from '../../shell/workspace'
import { slotTabs } from './model'

const pickedKey = (slot: string) => `tting-os.view.${slot}`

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
  const workspace = useWorkspace()
  const context = React.useMemo(() => ({ workspace }), [workspace])

  const pick = (key: string) => {
    setPicked(key)
    try {
      localStorage.setItem(pickedKey(slot), key)
    } catch {
      /* 이번 실행에만 쓴다 */
    }
  }

  if (views.error)
    return (
      <div className="px-6 py-4">
        <ErrorLine onRetry={views.reload} retryLabel={t('common.retry')}>
          {t('common.load_failed')}: {views.error}
        </ErrorLine>
      </div>
    )
  if (!views.data) return <SkeletonList className="px-6 py-4" rows={6} />
  const view = tabs.find((x) => x.tab.key === picked || x.base.key === picked)?.tab ?? tabs[0]?.tab
  if (!view) return <EmptyState icon={<Puzzle />} title={t('plugins.view.none')} />
  const swappable = tabs.filter((x) => x.candidates.length > 0)

  return (
    <div className="flex h-full min-h-0 flex-col" data-slot={slot}>
      <SlotFrame view={view} route={route} active={active} context={context} />
      {/* 보기가 둘 이상일 때의 전환은 아래에 둔다: 제목 줄의 자리와 높이를 바꾸지 않는다 */}
      {tabs.length > 1 || swappable.length ? (
        <div data-slot-views className="flex h-10 shrink-0 items-center justify-end gap-2 border-t border-line px-screen-x">
          {tabs.length > 1 ? (
            <Segmented<string>
              aria-label={t('plugins.view.choose_for', { name: tabs[0]!.base.label })}
              value={view.key}
              onChange={pick}
              options={tabs.map((x) => ({ value: x.tab.key, label: x.tab.label }))}
            />
          ) : null}
          {swappable.length ? <ViewChooser slot={slot} rows={swappable} onDone={views.reload} /> : null}
        </div>
      ) : null}
    </div>
  )
}

function SlotFrame({ view, route, active, context }: { view: PluginView; route: Route; active: boolean; context: Record<string, unknown> }) {
  const t = useT()
  const frame = useLatest('plugins.frame', { id: view.plugin, view: view.id }, { active, scopes: ['plugins', 'settings'] })
  if (frame.error)
    return (
      <div className="px-6 py-4">
        <ErrorLine onRetry={frame.reload} retryLabel={t('common.retry')}>
          {frame.error}
        </ErrorLine>
      </div>
    )
  if (!frame.data) return <SkeletonList className="px-6 py-4" rows={6} />
  if (fixtureMode && !frame.data.builtin) return <EmptyState icon={<Puzzle />} title={view.label} description={t('plugins.frame_fixture')} />
  return (
    <div className="flex min-h-0 flex-1 flex-col" data-plugin-view={view.key}>
      <PluginFrame key={frame.data.id} info={frame.data} active={active} route={route} context={context} label={view.label} ownDrops={frame.data.builtin} />
    </div>
  )
}

/** 화면 등록표에 놓는 보기 자리 화면 */
export const slotScreen = (slot: string) =>
  function SlotScreen(p: ScreenProps) {
    return <ScreenSlot slot={slot} {...p} />
  }
