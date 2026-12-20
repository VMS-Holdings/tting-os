// 사이드바 「플러그인」 안의 두 화면(플러그인 · Marketplace)을 오가는 전환
import { Segmented } from '@tting-task-manager/ui'
import { useT } from '../../i18n'
import { go } from '../../shell/nav'

type Section = 'plugins' | 'market'

export function PluginSections({ at }: { at: Section }) {
  const t = useT()
  return (
    <Segmented<Section>
      aria-label={t('shell.nav_plugins')}
      value={at}
      onChange={(v) => v !== at && go({ screen: v })}
      options={[
        { value: 'plugins', label: t('shell.nav_plugins') },
        { value: 'market', label: t('shell.nav_market') },
      ]}
    />
  )
}
