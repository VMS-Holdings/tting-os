// 화면 제목 줄의 세 단추(검색 · 할 일 합치기 · 새 할 일)와 「새 프로젝트」 · 「AI CLI 준비」가 셸에 청하는 동작과, 셸이 보이는 화면에 보내는 명령.
// 새 할 일은 셸의 떠 있는 입력이 받는다 (shell/float.ts). 화면에 가는 명령은 합치기 하나다.
// 셸 문서와 보기 칸 문서가 같은 모듈을 따로 갖는다: 칸에서는 동작이 셸 메시지로 나가고, 명령은 셸 메시지로 들어온다.
import * as React from 'react'

export const SHELL_ACTIONS = ['search', 'merge', 'new_task', 'new_project', 'new_workspace', 'cli_setup'] as const
export type ShellAction = (typeof SHELL_ACTIONS)[number]
export const isShellAction = (v: unknown): v is ShellAction => (SHELL_ACTIONS as readonly unknown[]).includes(v)

let run: (a: ShellAction) => void = () => {}

/** 셸은 동작을 하는 함수를, 보기 칸은 셸에 보내는 함수를 건다 */
export function handleShellActions(f: (a: ShellAction) => void): void {
  run = f
}

export const shellAction = (a: ShellAction): void => run(a)

/** 화면이 받는 명령: 합치기 모드 시작 */
export const SCREEN_COMMANDS = ['merge'] as const
export type ScreenCommand = (typeof SCREEN_COMMANDS)[number]
export const isScreenCommand = (v: unknown): v is ScreenCommand => (SCREEN_COMMANDS as readonly unknown[]).includes(v)

type Taker = (c: ScreenCommand) => boolean

const WAIT_MS = 5000
const takers = new Set<Taker>()
let waiting: { command: ScreenCommand; at: number } | null = null
const subs = new Set<() => void>()

const fresh = () => (waiting && Date.now() - waiting.at < WAIT_MS ? waiting.command : null)
const setWaiting = (w: typeof waiting) => {
  waiting = w
  subs.forEach((f) => f())
}

/** 지금 받을 화면이 있으면 보내고 true */
export function sendCommand(c: ScreenCommand): boolean {
  for (const t of takers) if (t(c)) return true
  return false
}

/** 받을 화면이 아직 없으면 그 화면이 준비될 때까지 잠깐 기다린다 */
export function queueCommand(c: ScreenCommand): void {
  if (!sendCommand(c)) setWaiting({ command: c, at: Date.now() })
}

const OWN_WAIT_MS = 1500

/** 지금 보이는 화면이 그 자리에서 한다. 받는 화면이 없으면 `orElse` 로 셸이 자기 창을 띄운다 (다른 화면으로 옮기지 않는다) */
// `owns`: 그 화면이 이 명령을 스스로 받는다. 아직 준비되지 않았으면 잠깐 기다리고, 끝내 받지 않을 때만 `orElse`
export function runInPlace(c: ScreenCommand, owns: boolean, orElse: () => void): void {
  if (sendCommand(c)) return
  if (!owns) return orElse()
  const mine = { command: c, at: Date.now() }
  setWaiting(mine)
  setTimeout(() => {
    if (waiting !== mine) return
    setWaiting(null)
    orElse()
  }, OWN_WAIT_MS)
}

/** 기다리는 명령을 다시 보내 본다 (화면 · 칸이 준비됐을 때) */
export function retryCommand(): void {
  const c = fresh()
  if (c && sendCommand(c)) setWaiting(null)
}

export function onCommand(t: Taker): () => void {
  takers.add(t)
  retryCommand()
  return () => {
    takers.delete(t)
  }
}

/** 받을 화면을 기다리는 명령 (할 일 화면이 내장 보기로 바꿔 받는다) */
export function useWaitingCommand(): ScreenCommand | null {
  return React.useSyncExternalStore(
    (f) => {
      subs.add(f)
      return () => subs.delete(f)
    },
    fresh,
  )
}

/** 이 화면이 명령 `c` 를 받는다 */
export function useCommand(c: ScreenCommand, f: () => void, on = true): void {
  const ref = React.useRef(f)
  React.useLayoutEffect(() => {
    ref.current = f
  })
  React.useEffect(() => {
    if (!on) return
    return onCommand((got) => {
      if (got !== c) return false
      ref.current()
      return true
    })
  }, [c, on])
}
