// 보관함 · 내 디렉토리 동작: 저장 · 넣기 · 빼기 · 지우기와 그 확인 창, 그리고 모델 평가의 진행 상태.
import { AlertDialog, toast } from '@tting-task-manager/ui'
import * as React from 'react'
import { call, CallError, errorText } from '../../api'
import type { AgentProvider, HubReview } from '../../api-types'
import { t as tt, useT } from '../../i18n'
import { AGENT_NAMES } from '../../parts/agents'

type Ask =
  | { kind: 'save'; key: string; name: string }
  | { kind: 'install' | 'reinstall'; key: string; name: string; provider: AgentProvider }
  | { kind: 'uninstall'; key: string; name: string; provider: AgentProvider; then?: () => void }
  | { kind: 'delete'; name: string }

const failed = (e: unknown) => toast(tt('common.error', { message: errorText(e) }), { level: 'error' })
const isConflict = (e: unknown): boolean => e instanceof CallError && e.code === 'conflict'

/** 넣고 빼는 스킬: 보관함 · 내 디렉토리의 key 와 이름 */
type Kept = { key: string; name: string }
const busyId = (key: string, provider: AgentProvider): string => `${provider}:${key}`

export type HubActions = ReturnType<typeof useHubActions>

export function useHubActions(onDone: () => void) {
  const t = useT()
  const [busy, setBusy] = React.useState<string | null>(null)
  const [ask, setAsk] = React.useState<Ask | null>(null)

  /** 같은 이름에 다른 내용이 있으면(conflict) 물어보고, 그 밖의 실패는 알린다 */
  const run = async (id: string, job: () => Promise<unknown>, done: string, onConflict?: Ask, then?: () => void) => {
    setBusy(id)
    try {
      await job()
      toast(done, { level: 'ok' })
      onDone()
      then?.()
    } catch (e) {
      if (onConflict && isConflict(e)) setAsk(onConflict)
      else failed(e)
    } finally {
      setBusy(null)
    }
  }

  const savedText = (name: string) => t('skillhub.saved_toast', { name })
  const installedText = (name: string, provider: AgentProvider) => t('skillhub.installed_toast', { name, provider: AGENT_NAMES[provider] })

  const save = (key: string, name: string) => run(`save:${key}`, () => call('skillhub.save', { key }), savedText(name), { kind: 'save', key, name })
  const install = ({ key, name }: Kept, provider: AgentProvider) =>
    run(busyId(key, provider), () => call('skillhub.install', { key, provider }), installedText(name, provider), { kind: 'install', key, name, provider })

  const confirmed = (a: Ask) => {
    if (a.kind === 'save') return run(`save:${a.key}`, () => call('skillhub.save', { key: a.key, replace: true }), savedText(a.name))
    if (a.kind === 'delete') return run(`delete:${a.name}`, () => call('skillhub.delete', { name: a.name }), t('skillhub.deleted_toast', { name: a.name }))
    const { key, name, provider } = a
    if (a.kind === 'uninstall')
      return run(busyId(key, provider), () => call('skillhub.uninstall', { key, provider }), t('skillhub.uninstalled_toast', { name, provider: AGENT_NAMES[provider] }), undefined, a.then)
    return run(busyId(key, provider), () => call('skillhub.install', { key, provider, replace: true }), installedText(name, provider))
  }

  const dialog = ask ? <AskDialog ask={ask} onClose={() => setAsk(null)} onConfirm={() => void confirmed(ask)} /> : null

  return {
    busy,
    busyWith: ({ key }: Pick<Kept, 'key'>, provider: AgentProvider) => busy === busyId(key, provider),
    save,
    install,
    reinstall: ({ key, name }: Kept, provider: AgentProvider) => setAsk({ kind: 'reinstall', key, name, provider }),
    /** `then` 은 뺀 뒤에 할 일 (상세에서 뺐으면 목록으로 돌아간다) */
    uninstall: ({ key, name }: Kept, provider: AgentProvider, then?: () => void) => setAsk({ kind: 'uninstall', key, name, provider, then }),
    remove: (name: string) => setAsk({ kind: 'delete', name }),
    dialog,
  }
}

function AskDialog({ ask, onClose, onConfirm }: { ask: Ask; onClose: () => void; onConfirm: () => void }) {
  const t = useT()
  const vars = { name: ask.name, provider: 'provider' in ask ? AGENT_NAMES[ask.provider] : '' }
  const text = {
    save: { title: t('skillhub.save_conflict_title', vars), description: t('skillhub.save_conflict_description'), confirm: t('skillhub.replace') },
    install: { title: t('skillhub.install_conflict_title', vars), description: t('skillhub.reinstall_description', vars), confirm: t('skillhub.replace') },
    reinstall: { title: t('skillhub.reinstall_title', vars), description: t('skillhub.reinstall_description', vars), confirm: t('skillhub.reinstall') },
    uninstall: { title: t('skillhub.uninstall_title', vars), description: t('skillhub.uninstall_description'), confirm: t('skillhub.take_out_short') },
    delete: { title: t('skillhub.delete_title', vars), description: t('skillhub.delete_description'), confirm: t('skillhub.library_remove') },
  }[ask.kind]
  return (
    <AlertDialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={text.title}
      description={text.description}
      confirmLabel={text.confirm}
      cancelLabel={t('common.cancel')}
      danger={ask.kind === 'uninstall' || ask.kind === 'delete'}
      onConfirm={onConfirm}
    />
  )
}

/** 데스크톱의 RPC 는 125초에 끊기지만 서버는 평가를 끝내고 `changed` 를 보낸다. 그때까지 기다리는 한도 */
const REVIEW_WAIT_MS = 240_000
const timedOut = (e: unknown): boolean => e instanceof CallError && (e.code === 'timeout' || e.error.key === 'common.state.timed_out')

export type HubReviews = ReturnType<typeof useReviews>

/** 평가는 몇 분 걸린다: 화면을 오가도 진행 중인 것이 남게 화면 한 장에 하나만 둔다 */
export function useReviews(onDone: () => void) {
  const [started, setStarted] = React.useState<Record<string, number>>({})
  const timers = React.useRef(new Map<string, ReturnType<typeof setTimeout>>())
  React.useEffect(() => () => timers.current.forEach(clearTimeout), [])

  const finish = React.useCallback((key: string) => {
    clearTimeout(timers.current.get(key))
    timers.current.delete(key)
    setStarted(({ [key]: _, ...rest }) => rest)
  }, [])

  const announce = (name: string, r: HubReview) => toast(tt('skillhub.review_done', { name, score: r.score }), { level: 'ok' })

  const start = async (key: string, name: string) => {
    if (started[key]) return
    setStarted((s) => ({ ...s, [key]: Date.now() }))
    try {
      announce(name, await call('skillhub.review', { key }))
      finish(key)
      onDone()
    } catch (e) {
      if (!timedOut(e)) {
        finish(key)
        return failed(e)
      }
      timers.current.set(
        key,
        setTimeout(() => {
          finish(key)
          toast(tt('skillhub.review_lost'), { level: 'error' })
        }, REVIEW_WAIT_MS),
      )
    }
  }

  /** 끊긴 뒤에 서버가 끝낸 평가가 상세에 실려 오면 마친다 */
  const settle = (key: string, name: string, review: HubReview | null) => {
    const since = started[key]
    if (!since || !timers.current.has(key) || !review || new Date(review.at).getTime() < since) return
    announce(name, review)
    finish(key)
  }

  return { running: (key: string) => !!started[key], start, settle }
}
