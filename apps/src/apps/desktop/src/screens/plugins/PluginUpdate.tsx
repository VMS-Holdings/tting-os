// 플러그인의 새 버전: 상세 머리 아래의 업데이트 띠와 「변경 사항」 탭.
import { Badge, Banner, Button, EmptyState, ErrorLine, Markdown, SkeletonList, Spinner } from '@tting-task-manager/ui'
import { ExternalLink, History } from 'lucide-react'
import type { PluginItem } from '../../api-types'
import { openUrl, rpcErrorText } from '../../api'
import { getLang, useT } from '../../i18n'
import { useLatest } from '../../shell/data'
import type { usePluginActions } from './actions'

/** 글이 적힌 언어 (플러그인 저장소의 CHANGELOG 는 영어로 쓴다) */
const NOTES_LANG = 'en'
const noImage = () => undefined
const openWeb = (href: string) => {
  if (/^https?:/.test(href)) void openUrl(href)
}

export function UpdateBanner({ p, actions, onChanges }: { p: PluginItem; actions: ReturnType<typeof usePluginActions>; onChanges?: () => void }) {
  const t = useT()
  if (!p.update) return null
  const busy = actions.busy === p.id
  const failed = !busy && p.update_error ? t('plugins.update_failed', { reason: rpcErrorText(p.update_error) }) : null
  const facts = [t('plugins.update_now', { version: p.version ?? '' }), p.enabled ? t('plugins.update_restarts') : null].filter(Boolean)
  return (
    <Banner
      tone={failed ? 'danger' : 'info'}
      title={t('plugins.update_out', { version: p.update })}
      actions={
        <>
          {onChanges ? (
            <Button size="sm" variant="ghost" onClick={onChanges}>
              {t('plugins.changes')}
            </Button>
          ) : null}
          <Button size="sm" variant="primary" disabled={busy} aria-busy={busy || undefined} onClick={() => void actions.update(p.id)} data-testid="plugin-update">
            {busy ? (
              <>
                <Spinner label={t('plugins.updating')} className="size-3.5" />
                <span aria-hidden>{t('plugins.updating')}</span>
              </>
            ) : (
              t(failed ? 'common.retry' : 'plugins.update')
            )}
          </Button>
        </>
      }
    >
      {failed ?? facts.join(' ')}
    </Banner>
  )
}

/** 버전마다의 변경 사항, 새것부터. 건너뛴 버전도 모두 「새 버전」으로 보인다 */
export function PluginChanges({ id }: { id: string }) {
  const t = useT()
  const { data, error, reload } = useLatest('plugins.changes', { id }, { scopes: ['plugins'] })
  if (error) {
    return (
      <ErrorLine onRetry={reload} retryLabel={t('common.retry')}>
        {error}
      </ErrorLine>
    )
  }
  if (!data) return <SkeletonList rows={4} />
  if (!data.items.length) return <EmptyState icon={<History />} title={t('plugins.changes_empty')} />
  return (
    <ol className="flex flex-col divide-y divide-line">
      {data.items.map((c) => (
        <li key={c.version} data-version={c.version} className="flex flex-col gap-2 py-5 first:pt-0">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-heading font-semibold text-ink tabular-nums">{c.version}</h3>
            {c.new ? <Badge tone="accent">{t('plugins.change_new')}</Badge> : null}
            {c.installed ? <Badge>{t('plugins.change_installed')}</Badge> : null}
            {c.needs_app ? <Badge tone="warn">{t('plugins.needs_app', { version: c.needs_app })}</Badge> : null}
            {c.released_at ? (
              <time dateTime={c.released_at} className="text-meta text-ink2">
                {new Intl.DateTimeFormat(getLang(), { dateStyle: 'medium' }).format(new Date(c.released_at))}
              </time>
            ) : null}
            <Button size="sm" variant="ghost" className="ml-auto" aria-label={t('plugins.changes_release_of', { version: c.version })} onClick={() => openWeb(c.url)}>
              {t('plugins.changes_release')}
              <ExternalLink />
            </Button>
          </div>
          {c.notes ? (
            <div lang={NOTES_LANG} className="max-w-prose">
              <Markdown compact onLink={openWeb} resolveImage={noImage}>
                {c.notes}
              </Markdown>
            </div>
          ) : (
            <p className="text-sub text-ink2">{t('plugins.change_none')}</p>
          )}
        </li>
      ))}
    </ol>
  )
}
