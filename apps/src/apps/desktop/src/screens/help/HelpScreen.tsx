import { Button, Card, CardHeader, Kbd, PageHeader, ScrollArea } from '@tting-os/ui'
import { BookOpen, GraduationCap } from 'lucide-react'
import { useT } from '../../i18n'
import { go, type ScreenProps } from '../../shell/nav'
import { SHORTCUT_GROUPS, SHORTCUTS } from '../../shell/shortcuts'
import { startTutorial } from '../../shell/tour'

// 단축키 가이드 (shell/shortcuts.ts 에서 만든다)
export default function HelpScreen(_: ScreenProps) {
  const t = useT()
  return (
    <div className="flex h-full min-h-0 flex-col">
      <PageHeader
        title={t('help.title')}
        description={t('help.description')}
        actions={
          <>
            <Button size="sm" onClick={startTutorial}>
              <GraduationCap />
              {t('shell.tour_replay')}
            </Button>
            <Button size="sm" onClick={() => go({ screen: 'docs' })}>
              <BookOpen />
              {t('help.open_docs')}
            </Button>
          </>
        }
      />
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
    </div>
  )
}
