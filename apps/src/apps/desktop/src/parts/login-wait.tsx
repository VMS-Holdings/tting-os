// 브라우저 로그인을 누른 뒤: 주소가 준비될 때까지 단추의 진행 상태, 브라우저에서 마치기를 기다리는 동안 그 자리에 보이는 상태와 「브라우저 다시 열기」 · 「취소」, 실패로 끝났을 때 그 줄에 남는 이유.
import * as React from 'react'
import { Button, type ButtonProps, cn, ErrorHelpLink, Spinner, toast } from '@tting-task-manager/ui'
import { errorText, fixtureMode, openUrl } from '../api'
import type { LoginFailure, PendingLogin } from '../api-types'
import { useT } from '../i18n'
import { act } from '../shell/data'

/** 끝나는 시각이 아직 안 된 것 */
export const stillWaiting = (logins: readonly PendingLogin[], now: number): PendingLogin[] => logins.filter((l) => Date.parse(l.expires_at) > now)

/** 이 줄이 기다리는 로그인. 다시 잇는 연결은 그 키로, 새 계정을 더하는 줄과 tting 로그인은 서비스로 찾는다 */
export const loginOf = (logins: readonly PendingLogin[], row: { connection: string } | { provider: string }): PendingLogin | undefined =>
  'connection' in row ? logins.find((l) => l.connection === row.connection) : logins.find((l) => l.connection === null && l.provider === row.provider)

/** 이 줄에서 방금 실패한 로그인. 찾는 법은 [`loginOf`] 와 같다 */
export const failureOf = (failures: readonly LoginFailure[] | null | undefined, row: { connection: string } | { provider: string }): LoginFailure | undefined =>
  'connection' in row ? failures?.find((f) => f.connection === row.connection) : failures?.find((f) => f.connection === null && f.provider === row.provider)

/** 실패한 로그인의 이유. 줄의 설명 자리에 놓는다. 다시 시도는 그 줄의 단추가 한다 */
export function LoginFailed({ failure }: { failure: LoginFailure }) {
  return (
    <span role="alert" data-error-box data-login-failed={failure.connection ?? failure.provider}>
      <span data-error-text className="text-danger">
        {failure.reason}
      </span>{' '}
      <ErrorHelpLink />
    </span>
  )
}

/** 기다리는 로그인만. 끝나는 시각(시작하고 15분)이 되면 서버에 다시 묻지 않고 화면이 스스로 치운다 */
export function useWaiting(logins: readonly PendingLogin[] | null | undefined): PendingLogin[] {
  const [now, setNow] = React.useState(() => Date.now())
  const left = stillWaiting(logins ?? [], now)
  const next = left.length > 0 ? Math.min(...left.map((l) => Date.parse(l.expires_at))) : null
  React.useEffect(() => {
    if (next === null) return
    const h = setTimeout(() => setNow(Math.max(Date.now(), next)), Math.max(0, next - Date.now()))
    return () => clearTimeout(h)
  }, [next])
  return left
}

/** 브라우저를 연 뒤 그 줄이 기다리는 상태로 바뀌기까지, 단추가 제 모습으로 잠깐 돌아오지 않게 진행 상태를 잇는 가장 긴 시간 */
const HOLD_MS = 2000

/**
 * 브라우저 로그인 단추의 진행 상태. 누르면 켜져 다시 눌리지 않고, 그 줄이 기다리는 상태가 되면 꺼진다.
 * `open` 은 브라우저를 열었으면 true. 열지 못했으면(실패 · 다른 방식) 바로 꺼진다.
 */
export function useStarting(waiting: PendingLogin | undefined): [starting: boolean, start: (open: () => Promise<boolean>) => void] {
  const [starting, setStarting] = React.useState(false)
  const hold = React.useRef<ReturnType<typeof setTimeout>>(undefined)
  React.useEffect(() => {
    if (waiting) setStarting(false)
  }, [waiting])
  React.useEffect(() => () => clearTimeout(hold.current), [])
  const start = (open: () => Promise<boolean>) => {
    if (starting) return
    setStarting(true)
    const release = () => setStarting(false)
    void open().then((opened) => {
      if (opened) hold.current = setTimeout(release, HOLD_MS)
      else release()
    }, release)
  }
  return [starting, start]
}

/** 로그인 단추 자리에 놓는다. 글자를 감출 자리(좁은 제목 줄)에서는 스피너가 상태를 읽어 준다 */
export function LoginWaiting({ login, size = 'sm', labelClassName }: { login: PendingLogin; size?: ButtonProps['size']; labelClassName?: string }) {
  const t = useT()
  const reopen = async () => {
    const r = await act('accounts.login_url', { id: login.id })
    // 브라우저를 열지 못하면 왜인지 알린다
    if (r && !fixtureMode) await openUrl(r.url).catch((e) => toast(t('common.error', { message: errorText(e) }), { level: 'error' }))
  }
  return (
    <span className="flex items-center gap-1.5" data-login-waiting={login.connection ?? login.provider}>
      <Spinner label={t('settings.connections.login_waiting')} className="size-3.5" />
      <span aria-hidden className={cn('text-meta whitespace-nowrap text-ink2', labelClassName)}>
        {t('settings.connections.login_waiting')}
      </span>
      <Button size={size} variant="ghost" onClick={() => void reopen()}>
        {t('settings.connections.login_reopen')}
      </Button>
      <Button size={size} variant="ghost" onClick={() => void act('accounts.login_cancel', { id: login.id })}>
        {t('common.cancel')}
      </Button>
    </span>
  )
}

/** 로그인 주소를 받아 브라우저를 열 때까지 단추 안에 보이는 것 (이름은 스피너가 읽어 준다) */
export function LoginStarting() {
  const t = useT()
  return (
    <>
      <Spinner label={t('settings.connections.login_starting')} className="size-3.5" />
      <span aria-hidden>{t('settings.connections.login_starting')}</span>
    </>
  )
}

/** tting 로그인 단추. 누르면 주소가 올 때까지 눌리지 않고, 브라우저에서 기다리는 동안은 그 상태로 바뀐다 */
export function TtingSignIn({ login, labelClassName, ...button }: { login: PendingLogin | null | undefined; labelClassName?: string } & Pick<ButtonProps, 'size' | 'variant'>) {
  const t = useT()
  const [waiting] = useWaiting(login ? [login] : null)
  const [starting, start] = useStarting(waiting)
  const signIn = async () => {
    const o = await act('tting.sign_in', {})
    if (o?.kind !== 'browser') return false
    if (!fixtureMode) await openUrl(o.url)
    toast(t('market.sign_in_continue'), { level: 'info' })
    return true
  }
  if (waiting) return <LoginWaiting login={waiting} size={button.size} labelClassName={labelClassName} />
  return (
    <Button {...button} disabled={starting} onClick={() => start(signIn)}>
      {starting ? <LoginStarting /> : t('market.sign_in')}
    </Button>
  )
}
