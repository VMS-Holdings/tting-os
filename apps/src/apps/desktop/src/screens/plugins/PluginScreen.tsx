// 플러그인 화면 (b02 §6-2 PluginFrame): 플러그인마다 따로인 출처의 iframe 과 postMessage 다리.
import { EmptyState, ErrorLine, pluginTokensCss, SkeletonList, toast } from '@tting-os/ui'
import { Puzzle } from 'lucide-react'
import * as React from 'react'
import { call, errorText, fixtureMode, openUrl } from '../../api'
import type { PluginFrameInfo } from '../../api-types'
import { useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import { fromTarget, go, type ScreenProps } from '../../shell/nav'
import { useTheme } from '../../shell/theme'
import { useSettings } from '../settings/useSettings'
import { frameSrc } from './model'

const LEVELS = ['info', 'ok', 'warn', 'error'] as const
type Level = (typeof LEVELS)[number]

export default function PluginScreen({ route, active }: ScreenProps) {
  const t = useT()
  const id = route.key ?? ''
  const frame = useLatest('plugins.frame', { id }, { active, skip: !id, scopes: ['plugins', 'settings'] })
  if (!id) return <EmptyState icon={<Puzzle />} title={t('plugins.frame_missing')} />
  if (frame.error) return <ErrorLine onRetry={frame.reload} retryLabel={t('common.retry')}>{frame.error}</ErrorLine>
  if (!frame.data) return <SkeletonList className="p-6" rows={3} />
  if (fixtureMode) return <EmptyState icon={<Puzzle />} title={frame.data.name} description={t('plugins.frame_fixture')} />
  return <Frame info={frame.data} active={active} />
}

function Frame({ info, active }: { info: PluginFrameInfo; active: boolean }) {
  const ref = React.useRef<HTMLIFrameElement>(null)
  const { theme } = useTheme()
  const { data: settings } = useSettings()
  const t = useT()
  const src = frameSrc(info, settings?.platform)

  const post = React.useCallback((msg: unknown) => ref.current?.contentWindow?.postMessage(msg, '*'), [])
  const init = React.useCallback(
    () =>
      post({
        kind: 'init',
        lang: info.lang,
        dir: info.dir,
        route: { screen: 'plugin', key: info.id },
        theme,
        tokens_css: pluginTokensCss,
        locale_messages: info.locale_messages,
      }),
    [post, info, theme],
  )

  React.useEffect(() => {
    const onMessage = (ev: MessageEvent) => {
      if (!ref.current || ev.source !== ref.current.contentWindow) return
      const m = (ev.data ?? {}) as Record<string, unknown>
      switch (m.kind) {
        case 'ready':
          init()
          break
        case 'call': {
          const seq = m.seq
          // 플러그인이 다른 id 를 넣어도 자기 id 로만 보낸다 (b02 §9-10).
          call('plugins.call', { id: info.id, method: String(m.method ?? ''), args: m.args ?? {} }).then(
            (value) => post({ kind: 'result', seq, ok: true, value }),
            (e: unknown) => post({ kind: 'result', seq, ok: false, error: { code: 'error', message: errorText(e) } }),
          )
          break
        }
        case 'open':
          if (typeof m.url === 'string' && /^https?:\/\//i.test(m.url)) void openUrl(m.url)
          break
        case 'toast': {
          const level = LEVELS.includes(m.level as Level) ? (m.level as Level) : 'info'
          toast(String(m.text ?? '').slice(0, 300), { level })
          break
        }
        case 'go': {
          const to = fromTarget(m.route)
          if (to) go(to)
          break
        }
      }
    }
    window.addEventListener('message', onMessage)
    return () => window.removeEventListener('message', onMessage)
  }, [info.id, init, post])

  React.useEffect(() => {
    if (active) post({ kind: 'tick' })
  }, [active, post])

  return (
    <iframe
      ref={ref}
      title={info.name}
      src={src}
      data-plugin-frame={info.id}
      sandbox="allow-scripts allow-same-origin allow-forms"
      className="h-full w-full flex-1 border-0 bg-bg"
      aria-label={t('plugins.frame_label', { name: info.name })}
    />
  )
}
