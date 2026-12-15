// 셸 쪽 시험 칸: 다른 출처의 칸 둘을 띄우고 FrameLink 로 call 에 답한다
import { FrameLink } from '../../src/parts/post-message'

const PLUGIN = `${location.protocol}//${location.hostname}:${new URLSearchParams(location.search).get('plugin')}`
const state = window as unknown as { legacy: Record<string, string> }
state.legacy = {}
const base = (name: string) => (name === 'same' ? '.' : PLUGIN)

for (const name of ['a', 'b', 'same']) {
  const f = document.createElement('iframe')
  f.dataset.name = name
  f.setAttribute('sandbox', 'allow-scripts allow-same-origin')
  const link: FrameLink = new FrameLink(
    () => f.contentWindow,
    (m) => {
      if (m.kind === 'ready') link.post({ kind: 'init', name })
      if (m.kind === 'call') link.post({ kind: 'result', seq: m.seq, ok: true, value: `${name}:${String(m.method)}` })
    },
  )
  window.addEventListener('message', (e) => link.fromWindow(e))
  f.addEventListener('load', () => link.loaded())
  f.src = `${base(name)}/plugin.html`
  document.body.append(f)
}

for (const name of ['cross', 'same']) {
  const legacy = document.createElement('iframe')
  window.addEventListener('message', (e) => {
    const m = e.data as { kind?: string; name?: string }
    if (m?.kind !== 'legacy' || m.name !== name) return
    state.legacy[name] = e.source === legacy.contentWindow ? 'frame' : e.source === window ? 'shell' : 'other'
  })
  legacy.src = `${base(name)}/legacy.html?name=${name}`
  document.body.append(legacy)
}
