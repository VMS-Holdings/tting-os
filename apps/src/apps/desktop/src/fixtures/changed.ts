import { emitLocal } from '../api'

/** 서버처럼 「바뀌었다」 이벤트를 보낸다. 화면은 이 이벤트를 받고 다시 읽는다. */
export function changed(scope: string, after = 0): void {
  setTimeout(() => emitLocal({ kind: 'changed', data: { scope } }), after)
}
