// 셸 ↔ 보기 칸 postMessage. WebKit 은 엄격 모드 꼬리 호출이면 MessageEvent.source 를 postMessage 함수의 창으로 정해(TNG-5272)
// 칸이 보낸 것은 source 대신 칸마다 연 MessagePort 로 받는다: 칸 `ready{port}` → 셸 `connect`+포트 → 그 뒤 포트로만 (b02 §6-2).

type Msg = Record<string, unknown>

/** 같은 출처면 보내는 창 자신의 postMessage 로, 다른 출처면 받는 창의 것으로 보낸다(다른 출처 창에는 빌려 쓸 수 없다) */
export function postTo(target: Window, msg: unknown, self: Window = window, transfer: Transferable[] = []): void {
  const send: (this: Window, message: unknown, targetOrigin: string, transfer?: Transferable[]) => void = self.postMessage
  try {
    send.call(target, msg, '*', transfer)
  } catch {
    target.postMessage(msg, '*', transfer)
  }
}

export function postPort(port: MessagePort, msg: unknown): void {
  port.postMessage(msg)
}

const RETRY_MS = 250
const RETRIES = 40

/** 셸 쪽: iframe 하나와의 연결. 칸 문서마다 `nonce` 가 달라 다시 읽힌 칸을 알아본다 */
export class FrameLink {
  private port: MessagePort | null = null
  private live = false
  private nonce: string | null = null
  private stale = false

  constructor(
    private readonly frame: () => Window | null | undefined,
    private readonly onMessage: (m: Msg) => void,
    private readonly self: Window = window,
  ) {}

  /** 창 `message` 이벤트 */
  fromWindow(ev: MessageEvent): void {
    const w = this.frame()
    if (!w) return
    const m = (ev.data ?? {}) as Msg
    const mine = ev.source === w
    if (m.kind === 'ready' && m.port === true) {
      const nonce = String(m.nonce ?? '')
      if (!mine && ev.source !== this.self && ev.source !== null) return
      if (nonce === this.nonce || (this.live && !mine && !this.stale)) return
      this.offer(w, nonce)
      return
    }
    if (mine && !this.live) this.onMessage(m)
  }

  post(msg: Msg): void {
    if (this.live && this.port) return postPort(this.port, msg)
    const w = this.frame()
    if (w) postTo(w, msg, this.self)
  }

  /** iframe `load`: 칸 문서가 바뀌었을 수 있다 */
  loaded(): void {
    this.stale = true
  }

  private offer(w: Window, nonce: string): void {
    this.port?.close()
    const ch = new MessageChannel()
    const p = ch.port1
    p.onmessage = (e) => {
      if (this.port !== p) return
      this.live = true
      this.onMessage((e.data ?? {}) as Msg)
    }
    Object.assign(this, { port: p, live: false, nonce, stale: false })
    postTo(w, { kind: 'connect' }, this.self, [ch.port2])
  }
}

/** 칸 쪽: 셸이 포트를 주면 포트로, 포트를 모르는 셸이면 창 메시지로 */
export function frameClient(onMessage: (m: Msg) => void, parentWin: Window = parent, self: Window = window) {
  let port: MessagePort | null = null
  let started = false
  let heard = false
  self.addEventListener('message', (e: MessageEvent) => {
    if (e.source !== parentWin) return
    const m = (e.data ?? {}) as Msg
    if (m.kind === 'connect' && e.ports[0]) {
      port?.close()
      port = e.ports[0]
      port.onmessage = (ev) => onMessage((ev.data ?? {}) as Msg)
      if (started) postPort(port, { kind: 'ready' })
      return
    }
    if (port) return
    if (m.kind === 'init') heard = true
    onMessage(m)
  })
  return {
    post(msg: Msg): void {
      if (port) postPort(port, msg)
      else postTo(parentWin, msg, self)
    },
    start(): void {
      started = true
      if (port) return postPort(port, { kind: 'ready' })
      const nonce = Math.random().toString(36).slice(2)
      let left = RETRIES
      const ask = () => {
        if (port || heard || left-- <= 0) return
        postTo(parentWin, { kind: 'ready', port: true, nonce }, self)
        setTimeout(ask, RETRY_MS)
      }
      ask()
    },
  }
}
