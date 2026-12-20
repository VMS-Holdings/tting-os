// Explorer(디스크)의 폴더 내주기와 오려 두기 · 복사해 두기. 오려 둔 것은 다른 폴더로 가도 남는다.
import * as React from 'react'
import { fixtureMode, openDisk, pickFolder } from '../../api'
import type { DiskRoot } from '../../api-types'
import { act } from '../../shell/data'
import { go } from '../../shell/nav'
import { appFor } from './model'

/** 브라우저(고정 자료)에는 폴더를 고르는 OS 창이 없다 */
const FIXTURE_PICK = '/Users/alex/Documents/reports'

export const openRoot = (r: DiskRoot, dir = ''): void => go({ screen: 'disk', key: r.path, ...(dir ? { doc: dir } : {}) })

/** 파일을 맞는 기본 앱으로 연다. 맞는 앱이 없으면 OS 의 기본 앱에 맡긴다 */
export function openFile(root: string, path: string): void {
  const app = appFor(path.slice(path.lastIndexOf('/') + 1))
  if (app) go({ screen: app, key: root, doc: path })
  else void act(openDisk(root, path, 'open'))
}

/** OS 창으로 폴더를 골라 내주고 Explorer 에서 연다 */
export async function grantFolder(): Promise<void> {
  const path = (await pickFolder()) ?? (fixtureMode ? FIXTURE_PICK : null)
  if (!path) return
  const made = await act('disk.grant', { path })
  if (made) openRoot(made)
}

export interface Clip {
  root: string
  /** 내준 폴더 아래 경로들 */
  paths: string[]
  cut: boolean
}

let clip: Clip | null = null
const subs = new Set<() => void>()

export function setClip(next: Clip | null): void {
  clip = next
  subs.forEach((f) => f())
}

const subscribe = (f: () => void) => {
  subs.add(f)
  return () => {
    subs.delete(f)
  }
}

export const useClip = (): Clip | null => React.useSyncExternalStore(subscribe, () => clip)
