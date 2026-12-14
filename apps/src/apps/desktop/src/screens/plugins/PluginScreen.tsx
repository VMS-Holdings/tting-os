// 플러그인 화면: 플러그인마다 따로인 출처의 iframe 과 postMessage 다리.
import { EmptyState, ErrorLine, SkeletonList } from '@tting-os/ui'
import { Puzzle } from 'lucide-react'
import * as React from 'react'
import { fixtureMode } from '../../api'
import { useT } from '../../i18n'
import { PluginFrame } from '../../parts/plugin-frame'
import { useLatest } from '../../shell/data'
import { type ScreenProps } from '../../shell/nav'

export default function PluginScreen({ route, active }: ScreenProps) {
  const t = useT()
  const id = route.key ?? ''
  const frameRoute = React.useMemo(() => ({ screen: 'plugin', key: id }), [id])
  const frame = useLatest('plugins.frame', { id }, { active, skip: !id, scopes: ['plugins', 'settings'] })
  if (!id) return <EmptyState icon={<Puzzle />} title={t('plugins.frame_missing')} />
  if (frame.error) return <ErrorLine onRetry={frame.reload} retryLabel={t('common.retry')}>{frame.error}</ErrorLine>
  if (!frame.data) return <SkeletonList className="p-6" rows={3} />
  if (fixtureMode) return <EmptyState icon={<Puzzle />} title={frame.data.name} description={t('plugins.frame_fixture')} />
  return <PluginFrame info={frame.data} active={active} route={frameRoute} />
}
