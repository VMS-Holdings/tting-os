import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it, vi } from 'vitest'
import { FrameLink, postTo } from './post-message'

const SRC = fileURLToPath(new URL('..', import.meta.url))

function sources(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const p = join(dir, e.name)
    if (e.isDirectory()) return sources(p)
    return /\.tsx?$/.test(e.name) && !/\.test\.tsx?$/.test(e.name) ? [p] : []
  })
}

describe('postTo', () => {
  it('sends with the sender window postMessage bound to the target', () => {
    const own = vi.fn()
    const theirs = vi.fn()
    const self = { postMessage: own } as unknown as Window
    const target = { postMessage: theirs } as unknown as Window
    postTo(target, { kind: 'result', seq: 1 }, self)
    expect(theirs).not.toHaveBeenCalled()
    expect(own).toHaveBeenCalledTimes(1)
    expect(own.mock.contexts[0]).toBe(target)
    expect(own.mock.calls[0]).toEqual([{ kind: 'result', seq: 1 }, '*', []])
  })

  it('falls back to the target postMessage for a cross-origin window', () => {
    const self = {
      postMessage: () => {
        throw new DOMException('Blocked a frame from accessing a cross-origin frame', 'SecurityError')
      },
    } as unknown as Window
    const theirs = vi.fn()
    postTo({ postMessage: theirs } as unknown as Window, { kind: 'init' }, self)
    expect(theirs).toHaveBeenCalledWith({ kind: 'init' }, '*', [])
  })

  it('is the only place that calls postMessage', () => {
    const direct = sources(SRC)
      .filter((f) => !f.endsWith('post-message.ts'))
      .filter((f) => /\.postMessage\s*\(/.test(readFileSync(f, 'utf8')))
      .map((f) => relative(SRC, f))
    expect(direct).toEqual([])
  })
})

const tick = () => new Promise((r) => setTimeout(r, 20))
const ev = (data: unknown, source: unknown) => ({ data, source }) as MessageEvent

function setup() {
  const sent: { msg: unknown; ports: MessagePort[] }[] = []
  const shell = { postMessage: vi.fn((msg: unknown, _o: string, ports: MessagePort[] = []) => sent.push({ msg, ports })) } as unknown as Window
  const frame = {} as Window
  const got: unknown[] = []
  const link = new FrameLink(() => frame, (m) => got.push(m), shell)
  return { sent, shell, frame, got, link }
}

describe('FrameLink', () => {
  it('answers a ready whose source WebKit misattributed to the shell with a port, then talks over it', async () => {
    const { sent, shell, got, link } = setup()
    link.fromWindow(ev({ kind: 'ready', port: true, nonce: 'a' }, shell))
    expect(sent).toHaveLength(1)
    expect(sent[0]!.msg).toEqual({ kind: 'connect' })
    const theirs = sent[0]!.ports[0]!
    const back: unknown[] = []
    theirs.onmessage = (e) => back.push(e.data)
    theirs.postMessage({ kind: 'ready' })
    await tick()
    expect(got).toEqual([{ kind: 'ready' }])
    link.post({ kind: 'init' })
    await tick()
    expect(back).toEqual([{ kind: 'init' }])
    expect(sent).toHaveLength(1)
    theirs.close()
  })

  it('keeps a live port when another frame asks, and offers again after its own frame reloads', async () => {
    const { sent, shell, link } = setup()
    link.fromWindow(ev({ kind: 'ready', port: true, nonce: 'a' }, shell))
    sent[0]!.ports[0]!.postMessage({ kind: 'ready' })
    await tick()
    link.fromWindow(ev({ kind: 'ready', port: true, nonce: 'b' }, shell))
    expect(sent).toHaveLength(1)
    link.loaded()
    link.fromWindow(ev({ kind: 'ready', port: true, nonce: 'c' }, shell))
    expect(sent).toHaveLength(2)
    link.fromWindow(ev({ kind: 'ready', port: true, nonce: 'c' }, shell))
    expect(sent).toHaveLength(2)
    for (const s of sent) s.ports[0]!.close()
  })

  it('serves a frame that does not know ports only when the source is its iframe', () => {
    const { frame, got, link } = setup()
    link.fromWindow(ev({ kind: 'ready' }, frame))
    link.fromWindow(ev({ kind: 'call', seq: 1 }, {}))
    expect(got).toEqual([{ kind: 'ready' }])
  })
})
