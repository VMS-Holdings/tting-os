// 도움말: 단축키 표(shell/shortcuts.ts 에서 만든다)와 앱 안 문서를 탭으로 나눈다. 앱 버전도 여기 보인다.
import { Button, Card, CardHeader, Kbd, ScrollArea, Tabs, TabsList, TabsTrigger } from '@tting-os/ui'
import { GraduationCap } from 'lucide-react'
import { useT } from '../../i18n'
import { ScreenHeader } from '../../parts/screen-header'
import { go, type ScreenProps } from '../../shell/nav'
import { SHORTCUT_GROUPS, SHORTCUTS } from '../../shell/shortcuts'
import { startTutorial } from '../../shell/tour'
import { Docs } from '../docs/DocsScreen'
import { useSettings } from '../settings/useSettings'

const DOCS = 'docs'

export default function HelpScreen({ route }: ScreenProps) {
  const t = useT()
  const version = useSettings().data?.version
  const tab = route.tab === DOCS ? DOCS : 'keys'
  return (
    <div className="flex h-full min-h-0 flex-col">
      <ScreenHeader
        title={t('help.title')}
        description={version ? t('shell.app_version', { version }) : undefined}
        actions={
          <Button onClick={startTutorial}>
            <GraduationCap />
            {t('shell.tour_replay')}
          </Button>
        }
        tabs={
          <Tabs value={tab} onValueChange={(v) => go(v === DOCS ? { screen: 'help', tab: DOCS } : { screen: 'help' })}>
            <TabsList className="border-b-0">
              <TabsTrigger value="keys">{t('help.tab_keys')}</TabsTrigger>
              <TabsTrigger value={DOCS}>{t('shell.nav_docs')}</TabsTrigger>
            </TabsList>
          </Tabs>
        }
      />
      {tab === DOCS ? (
        <Docs doc={route.doc} />
      ) : (
        <ScrollArea className="flex-1">
          <div className="mx-auto grid max-w-page-full grid-cols-2 items-start gap-4 px-6 py-5">
            {SHORTCUT_GROUPS.map((g) => (
              <Card key={g.id}>
                <CardHeader title={t(g.label)} />
                <ul className="px-2 pb-2">
                  {SHORTCUTS.filter((s) => s.group === g.id).map((s) => (
                    <li key={s.label + s.keys.join('')} className="flex min-h-9 items-center gap-3 rounded-md px-2 py-1.5 hover:bg-hover">
                      <span className="min-w-0 flex-1 text-sub text-ink">{t(s.label)}</span>
                      <span className="flex shrink-0 items-center gap-1">
                        {s.keys.map((k, i) => (k === '–' ? <span key={i} className="text-meta text-ink2">–</span> : <Kbd key={i}>{k}</Kbd>))}
                      </span>
                    </li>
                  ))}
                </ul>
              </Card>
            ))}
          </div>
        </ScrollArea>
      )}
    </div>
  )
}
