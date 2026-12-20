// 앱 이름이 바뀌기 전에 localStorage 에 둔 화면 설정(고른 workspace · 확대 · 보기)을 새 이름의 키로 옮긴다.
// main.tsx 가 맨 먼저 불러, 다른 모듈이 그 값을 읽기 전에 끝난다.
const OLD = 'tting-os.' // keep-legacy-name
const NOW = 'tting-task-manager.'

type Store = Pick<Storage, 'length' | 'key' | 'getItem' | 'setItem' | 'removeItem'>

export function adoptStoredKeys(store: Store): void {
  const old: string[] = []
  for (let i = 0; i < store.length; i++) {
    const k = store.key(i)
    if (k?.startsWith(OLD)) old.push(k)
  }
  for (const k of old) {
    const now = NOW + k.slice(OLD.length)
    const v = store.getItem(k)
    if (v !== null && store.getItem(now) === null) store.setItem(now, v)
    store.removeItem(k)
  }
}

try {
  if (typeof localStorage !== 'undefined') adoptStoredKeys(localStorage)
} catch {
  /* 저장소를 못 쓰는 창이면 넘어간다 */
}
