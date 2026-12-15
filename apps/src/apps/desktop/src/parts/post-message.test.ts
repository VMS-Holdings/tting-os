import { readdirSync, readFileSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { describe, expect, it, vi } from 'vitest'
import { postTo } from './post-message'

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
    expect(own.mock.calls[0]).toEqual([{ kind: 'result', seq: 1 }, '*'])
  })

  it('falls back to the target postMessage for a cross-origin window', () => {
    const self = {
      postMessage: () => {
        throw new DOMException('Blocked a frame from accessing a cross-origin frame', 'SecurityError')
      },
    } as unknown as Window
    const theirs = vi.fn()
    postTo({ postMessage: theirs } as unknown as Window, { kind: 'init' }, self)
    expect(theirs).toHaveBeenCalledWith({ kind: 'init' }, '*')
  })

  it('is the only place that calls postMessage on another window', () => {
    const direct = sources(SRC)
      .filter((f) => !f.endsWith('post-message.ts'))
      .filter((f) => /\.postMessage\s*\(/.test(readFileSync(f, 'utf8')))
      .map((f) => relative(SRC, f))
    expect(direct).toEqual([])
  })
})
