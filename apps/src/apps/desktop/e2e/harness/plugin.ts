// 외부 플러그인처럼 다른 출처 · ES 모듈(엄격 모드)에서 frameClient 로 셸과 왕복한다
import { frameClient } from '../../src/parts/post-message'

const out = document.getElementById('out')!
const client = frameClient((m) => {
  if (m.kind === 'init') client.post({ kind: 'call', seq: 1, method: 'ping' })
  if (m.kind === 'result') out.textContent = String(m.value)
})
client.start()
