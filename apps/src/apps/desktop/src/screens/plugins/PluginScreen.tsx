// 플러그인 화면: 셸이 그리는 제목 줄 아래, 플러그인마다 따로인 출처의 iframe 과 postMessage 다리.
import { EmptyState, ErrorLine, SkeletonList } from '@tting-os/ui'
import { Puzzle } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import { useT } from '../../i18n'
import { PluginFrame } from '../../parts/plugin-frame'
import { ScreenHeader } from '../../parts/screen-header'
import { useLatest } from '../../shell/data'
import { type ScreenProps } from '../../shell/nav'

export default function PluginScreen({ route, active }: ScreenProps) {
  const t = useT()
  const id = route.key ?? ''
  const frameRoute = React.useMemo(() => ({ screen: 'plugin', key: id }), [id])
  const frame = useLatest('plugins.frame', { id }, { active, skip: !id, scopes: ['plugins', 'settings'] })
  const body = !id ? (
    <EmptyState icon={<Puzzle />} title={t('plugins.frame_missing')} />
  ) : frame.error ? (
    <ErrorLine className="p-6" onRetry={frame.reload} retryLabel={t('common.retry')}>
      {frame.error}
    </ErrorLine>
  ) : !frame.data ? (
    <SkeletonList className="p-6" rows={3} />
  ) : fixtureMode ? (
    <EmptyState icon={<Puzzle />} title={frame.data.name} description={t('plugins.frame_fixture')} />
  ) : (
    <PluginFrame info={frame.data} active={active} route={frameRoute} />
  )
  return (
    <div className="flex h-full min-h-0 flex-col">
      <ScreenHeader title={frame.data?.name ?? t('shell.nav_plugins')} />
      {body}
    </div>
  )
}
