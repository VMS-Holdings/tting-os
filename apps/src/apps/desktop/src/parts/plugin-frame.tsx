// 플러그인 iframe 과 셸 사이의 postMessage 다리. 플러그인은 칸 안만 그리고, 메뉴 · 확인 창 · 끌기 미리보기는 셸이 그린다.
import { AlertDialog, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, pluginTokensCss, toast } from '@tting-os/ui'
import * as React from 'react'
import { call, errorText, liveBrowser, openUrl } from '../api'
import type { PluginFrameInfo } from '../api-types'
import { useT } from '../i18n'
import { eventScope, frameSrc } from '../screens/plugins/model'
import { useSettings } from '../screens/settings/useSettings'
import { useServerEvent } from '../shell/data'
import { fromTarget, go, taskRoute } from '../shell/nav'
import { useTheme } from '../shell/theme'

const LEVELS = ['info', 'ok', 'warn', 'error'] as const
type Level = (typeof LEVELS)[number]
const LABEL_MAX = 120

type MenuEntry = { id: string; label: string; danger?: boolean; disabled?: boolean } | { separator: true }
type MenuAsk = { seq: unknown; x: number; y: number; items: MenuEntry[] }
type ConfirmAsk = { seq: unknown; title: string; body?: string; confirm: string; danger: boolean; then?: () => void }

const DRAG_OFFSET = 12
/** 셸이 포인터 자리에 그리는 것 (메뉴 기준점 · 끌기 미리보기) */
const at = (x: number, y: number) => (el: HTMLElement | null) => {
  if (!el) return
  el.style.left = `${x}px`
  el.style.top = `${y}px`
}

const clip = (v: unknown, n = LABEL_MAX) => String(v ?? '').slice(0, n)

function menuItems(v: unknown): MenuEntry[] {
  if (!Array.isArray(v)) return []
  return v.slice(0, 40).flatMap((x: Record<string, unknown>): MenuEntry[] => {
    if (x?.separator) return [{ separator: true }]
    if (typeof x?.id !== 'string') return []
    return [{ id: x.id, label: clip(x.label), danger: !!x.danger, disabled: !!x.disabled }]
  })
}

export function PluginFrame({
  info,
  active,
  route,
  context,
}: {
  info: PluginFrameInfo
  active: boolean
  route: unknown
  /** 보기 자리에서 셸이 가진 거르기 · 검색 · workspace. 바뀌면 `context` 로 알린다 */
  context?: Record<string, unknown>
}) {
  const ref = React.useRef<HTMLIFrameElement>(null)
  const { theme } = useTheme()
  const { data: settings } = useSettings()
  const t = useT()
  const [menu, setMenu] = React.useState<MenuAsk | null>(null)
  const [confirm, setConfirm] = React.useState<ConfirmAsk | null>(null)
  const [drag, setDrag] = React.useState<{ label: string; x: number; y: number } | null>(null)
  const src = frameSrc(info, settings?.platform, liveBrowser)
  const ctxRef = React.useRef(context)
  ctxRef.current = context

  const post = React.useCallback((msg: unknown) => ref.current?.contentWindow?.postMessage(msg, '*'), [])
  const init = React.useCallback(
    () =>
      post({
        kind: 'init',
        lang: info.lang,
        dir: info.dir,
        route,
        view: info.view ?? null,
        theme,
        tokens_css: pluginTokensCss,
        locale_messages: info.locale_messages,
        context: ctxRef.current ?? null,
      }),
    [post, info, theme, route],
  )

  const hostCall = React.useCallback(
    (seq: unknown, method: string, args: unknown) =>
      call('plugins.host_call', { id: info.id, method, args }).then(
        (value) => post({ kind: 'result', seq, ok: true, value }),
        (e: unknown) => post({ kind: 'result', seq, ok: false, error: { code: 'error', message: errorText(e) } }),
      ),
    [info.id, post],
  )

  React.useEffect(() => {
    const onMessage = (ev: MessageEvent) => {
      if (!ref.current || ev.source !== ref.current.contentWindow) return
      const m = (ev.data ?? {}) as Record<string, unknown>
      switch (m.kind) {
        case 'ready':
          init()
          break
        case 'call':
          // 플러그인이 다른 id 를 넣어도 자기 id 로만 보낸다.
          call('plugins.call', { id: info.id, method: String(m.method ?? ''), args: m.args ?? {} }).then(
            (value) => post({ kind: 'result', seq: m.seq, ok: true, value }),
            (e: unknown) => post({ kind: 'result', seq: m.seq, ok: false, error: { code: 'error', message: errorText(e) } }),
          )
          break
        case 'host': {
          const method = String(m.method ?? '')
          if (method === 'app.delete')
            setConfirm({
              seq: m.seq,
              title: t('tasks.delete_title'),
              confirm: t('common.delete'),
              danger: true,
              then: () => void hostCall(m.seq, method, m.args ?? {}),
            })
          else void hostCall(m.seq, method, m.args ?? {})
          break
        }
        case 'menu': {
          const rect = ref.current.getBoundingClientRect()
          setMenu({ seq: m.seq, x: rect.left + Number(m.x ?? 0), y: rect.top + Number(m.y ?? 0), items: menuItems(m.items) })
          break
        }
        case 'confirm':
          setConfirm({ seq: m.seq, title: clip(m.title), body: m.body ? clip(m.body, 600) : undefined, confirm: clip(m.confirm) || t('plugins.view.confirm'), danger: !!m.danger })
          break
        case 'open_task':
          if (typeof m.ref === 'string') go(taskRoute(m.ref))
          break
        case 'drag_start':
          setDrag({ label: clip(m.label), x: -1, y: -1 })
          break
        case 'drag_end':
          setDrag(null)
          break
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
  }, [info.id, init, post, hostCall, t])

  // 끌기가 칸 밖으로 나가면 셸이 미리보기를 그린다.
  React.useEffect(() => {
    if (!drag) return
    const move = (e: DragEvent) => setDrag((d) => (d ? { ...d, x: e.clientX, y: e.clientY } : d))
    const end = () => setDrag(null)
    window.addEventListener('dragover', move)
    window.addEventListener('drop', end)
    window.addEventListener('dragend', end)
    return () => {
      window.removeEventListener('dragover', move)
      window.removeEventListener('drop', end)
      window.removeEventListener('dragend', end)
    }
  }, [drag])

  React.useEffect(() => {
    if (context) post({ kind: 'context', context })
  }, [context, post])

  React.useEffect(() => {
    if (active) post({ kind: 'tick' })
  }, [active, post])

  useServerEvent((e) => {
    const scope = eventScope(e.kind, (e.data as { scope?: string } | undefined)?.scope)
    if (scope && info.scopes?.includes(scope)) post({ kind: 'event', event: e })
  })

  // 고르기와 닫기가 한 번씩 불려도 답은 한 번만 보낸다.
  const answered = React.useRef<unknown>(null)
  const answerMenu = (id: string | null) => {
    if (menu && answered.current !== menu) {
      answered.current = menu
      post({ kind: 'menu_result', seq: menu.seq, id })
    }
    setMenu(null)
  }
  const answerConfirm = (ok: boolean) => {
    if (!confirm || answered.current === confirm) return
    answered.current = confirm
    if (confirm.then) {
      if (ok) confirm.then()
      else post({ kind: 'result', seq: confirm.seq, ok: false, error: { code: 'canceled', message: t('common.cancel') } })
    } else post({ kind: 'confirm_result', seq: confirm.seq, ok })
    setConfirm(null)
  }

  return (
    <>
      <iframe
        ref={ref}
        title={info.name}
        src={src}
        data-plugin-frame={info.id}
        sandbox="allow-scripts allow-same-origin allow-forms"
        className="h-full w-full flex-1 border-0 bg-bg"
        aria-label={t('plugins.frame_label', { name: info.name })}
      />
      {menu ? (
        <Menu open onOpenChange={(o) => !o && answerMenu(null)}>
          <MenuTrigger asChild>
            <span aria-hidden className="pointer-events-none fixed size-0" ref={at(menu.x, menu.y)} />
          </MenuTrigger>
          <MenuContent align="start" sideOffset={0} data-plugin-menu={info.id}>
            {menu.items.map((it, i) =>
              'separator' in it ? (
                <MenuSeparator key={`s${i}`} />
              ) : (
                <MenuItem key={it.id} disabled={it.disabled} danger={it.danger} onSelect={() => answerMenu(it.id)}>
                  {it.label}
                </MenuItem>
              ),
            )}
          </MenuContent>
        </Menu>
      ) : null}
      {confirm ? (
        <AlertDialog
          open
          onOpenChange={(o) => !o && answerConfirm(false)}
          title={confirm.title}
          description={confirm.body}
          confirmLabel={confirm.confirm}
          cancelLabel={t('common.cancel')}
          danger={confirm.danger}
          onConfirm={() => answerConfirm(true)}
        />
      ) : null}
      {drag && drag.x >= 0 ? (
        <div
          aria-hidden
          data-plugin-drag
          className="pointer-events-none fixed z-50 rounded-md border border-line bg-panel px-2 py-1 text-sub text-ink shadow-md"
          ref={at(drag.x + DRAG_OFFSET, drag.y + DRAG_OFFSET)}
        >
          {drag.label}
        </div>
      ) : null}
    </>
  )
}
