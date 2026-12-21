// 대화 속 상대 경로(`src/app.ts:42`)가 가리키는 파일. 서버가 그 글을 쓸 때 일하던 폴더에서 찾고, 있는 파일만 링크가 된다
import type { FindFile } from '@tting-task-manager/ui'
import * as React from 'react'
import { call, onServerEvent } from '../../api'
import { debounce } from '../../shell/debounce'

interface Met {
  session: string
  /** 경로를 적은 메시지. Run 의 결과는 메시지가 아니라 없다 */
  seq: number | null
  path: string
}
const keyOf = (m: Met) => JSON.stringify([m.session, m.seq, m.path])
/** 서버가 한 번에 찾는 수 (`written_files.rs`) */
const BATCH = 300
/** 대화가 파일을 잇달아 쓰면 멎은 뒤 한 번만 다시 묻는다 */
const AGAIN_MS = 500

/**
 * 메시지 순번을 주면 그 메시지의 `FindFile` 을 준다. 그리면서 만난 모르는 경로를 모아 그린 뒤 한 번에 묻는다.
 * 대화가 파일을 쓰면 못 찾았던 것을 다시 묻는다.
 */
export function useWrittenFiles(session: string | null | undefined): (seq?: number) => FindFile | undefined {
  const [found, setFound] = React.useState<ReadonlyMap<string, string>>(new Map())
  const met = React.useRef(new Map<string, Met>())
  const asked = React.useRef(new Set<string>())

  const ask = React.useCallback(() => {
    if (!session) return
    const fresh = [...met.current].filter(([k, m]) => m.session === session && !asked.current.has(k))
    for (const [k] of fresh) asked.current.add(k)
    for (let i = 0; i < fresh.length; i += BATCH) {
      const paths = fresh.slice(i, i + BATCH).map(([, { seq, path }]) => ({ seq, path }))
      call('chat.find_files', { session, paths }).then(
        ({ items }) => {
          if (items.length) setFound((was) => new Map([...was, ...items.map((f) => [keyOf({ session, seq: f.seq, path: f.path }), f.file] as const)]))
        },
        () => {}, // 못 물은 것은 글로 남고, 다음에 파일이 바뀔 때 다시 묻는다
      )
    }
  }, [session])
  // 새로 만난 경로는 그린 뒤에야 안다
  React.useEffect(ask)

  React.useEffect(() => {
    const again = debounce(() => {
      for (const k of asked.current) if (!found.has(k)) asked.current.delete(k)
      ask()
    }, AGAIN_MS)
    const off = onServerEvent((e) => {
      if (e.kind === 'changed' && e.data.scope === 'chat_files') again()
    })
    return () => {
      off()
      again.cancel()
    }
  }, [ask, found])

  // 답이 그대로면 같은 함수를 준다 (마크다운 부품을 다시 만들지 않게)
  return React.useMemo(() => {
    const made = new Map<number | null, FindFile>()
    return (at) => {
      if (!session) return undefined
      const seq = at ?? null
      let find = made.get(seq)
      if (!find) {
        find = (path) => {
          const m = { session, seq, path }
          const key = keyOf(m)
          met.current.set(key, m)
          return found.get(key)
        }
        made.set(seq, find)
      }
      return find
    }
  }, [session, found])
}
