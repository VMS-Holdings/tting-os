// @vitest-environment jsdom
import * as React from 'react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

type Ask = { session: string; paths: { seq: number | null; path: string }[] }
/** 서버에 있는 파일. 바꾸면 다음 물음부터 답이 바뀐다 */
const disk = vi.hoisted(() => new Map<string, string>())
const call = vi.hoisted(() =>
  vi.fn(async (_method: string, a: unknown) => {
    const { paths } = a as Ask
    if (disk.has('down')) throw new Error('down')
    return { items: paths.flatMap((p) => (disk.has(p.path) ? [{ ...p, file: `${disk.get(p.path)}#${p.seq}` }] : [])) }
  }),
)
vi.mock('../../api', async (orig) => ({ ...(await orig<typeof import('../../api')>()), call }))

import { emitLocal } from '../../api'
import { useWrittenFiles } from './written-files'

;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
let root: Root
let host: HTMLElement
let finds: unknown[] = []

/** 메시지마다 경로 하나를 그린다: 찾은 파일 또는 `-` */
function Probe({ session, written }: { session: string | null; written: [number | undefined, string][] }) {
  const at = useWrittenFiles(session)
  finds = written.map(([seq]) => at(seq))
  return React.createElement('p', null, written.map(([seq, path]) => at(seq)?.(path) ?? '-').join(' '))
}
const show = (session: string | null, written: [number | undefined, string][]) => act(async () => root.render(React.createElement(Probe, { session, written })))
const asked = () => call.mock.calls.map(([, a]) => (a as Ask).paths.map((p) => `${(a as Ask).session}:${p.seq}:${p.path}`))
const wrote = () =>
  act(async () => {
    emitLocal({ kind: 'changed', data: { scope: 'chat_files' } })
    await vi.advanceTimersByTimeAsync(1_000)
  })

beforeEach(() => {
  vi.useFakeTimers()
  call.mockClear()
  disk.clear()
  host = document.body.appendChild(document.createElement('div'))
  root = createRoot(host)
})
afterEach(async () => {
  await act(async () => root.unmount())
  host.remove()
  vi.useRealTimers()
})

describe('useWrittenFiles', () => {
  it('그리며 만난 경로를 한 번에 묻고, 있는 것만 답한다. 같은 것은 다시 묻지 않는다', async () => {
    disk.set('src/a.ts', '/w/a')
    await show('S1', [[1, 'src/a.ts'], [2, 'src/gone.ts'], [undefined, 'src/a.ts']])
    expect(host.textContent).toBe('/w/a#1 - /w/a#null')
    expect(asked()).toEqual([['S1:1:src/a.ts', 'S1:2:src/gone.ts', 'S1:null:src/a.ts']])
    await show('S1', [[1, 'src/a.ts'], [2, 'src/gone.ts'], [undefined, 'src/a.ts']])
    expect(call).toHaveBeenCalledTimes(1)
  })

  it('새 메시지의 경로만 더 묻고, 앞의 링크는 그대로 있다', async () => {
    disk.set('src/a.ts', '/w/a').set('src/b.ts', '/w/b')
    await show('S1', [[1, 'src/a.ts']])
    await show('S1', [[1, 'src/a.ts'], [2, 'src/b.ts']])
    expect(host.textContent).toBe('/w/a#1 /w/b#2')
    expect(asked()).toEqual([['S1:1:src/a.ts'], ['S1:2:src/b.ts']])
  })

  it('대화가 파일을 쓰면 못 찾았던 것만 다시 묻는다. 잇달아 써도 한 번이다', async () => {
    disk.set('src/a.ts', '/w/a')
    await show('S1', [[1, 'src/a.ts'], [2, 'src/new.ts']])
    disk.set('src/new.ts', '/w/new')
    await act(async () => {
      for (let i = 0; i < 5; i++) emitLocal({ kind: 'changed', data: { scope: 'chat_files' } })
    })
    await wrote()
    expect(host.textContent).toBe('/w/a#1 /w/new#2')
    expect(asked()).toEqual([['S1:1:src/a.ts', 'S1:2:src/new.ts'], ['S1:2:src/new.ts']])
    await wrote()
    expect(call).toHaveBeenCalledTimes(2)
  })

  it('다른 대화로 옮기면 앞 대화의 답을 쓰지 않는다', async () => {
    disk.set('src/a.ts', '/w/a')
    await show('S1', [[1, 'src/a.ts']])
    disk.clear()
    await show('S2', [[1, 'src/a.ts']])
    expect(host.textContent).toBe('-')
    expect(asked()).toEqual([['S1:1:src/a.ts'], ['S2:1:src/a.ts']])
    await show(null, [[1, 'src/a.ts']])
    expect(host.textContent).toBe('-')
    expect(call).toHaveBeenCalledTimes(2)
  })

  it('서버가 답하지 못하면 글로 남고, 되풀이해 묻지 않는다', async () => {
    disk.set('down', '')
    await show('S1', [[1, 'src/a.ts']])
    await show('S1', [[1, 'src/a.ts']])
    expect(host.textContent).toBe('-')
    expect(call).toHaveBeenCalledTimes(1)
    disk.clear()
    disk.set('src/a.ts', '/w/a')
    await wrote()
    expect(host.textContent).toBe('/w/a#1')
  })

  it('답이 그대로면 같은 함수를 준다 (링크를 다시 만들지 않는다)', async () => {
    disk.set('src/a.ts', '/w/a')
    await show('S1', [[1, 'src/a.ts']])
    const before = finds[0]
    await show('S1', [[1, 'src/a.ts']])
    expect(finds[0]).toBe(before)
  })

  it('한 번에 300개까지 나눠 묻는다', async () => {
    await show('S1', Array.from({ length: 650 }, (_, i) => [i, `src/f${i}.ts`] as [number, string]))
    expect(asked().map((a) => a.length)).toEqual([300, 300, 50])
  })
})
