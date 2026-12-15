import * as React from 'react'

/** 주소가 가리키는 행(`data-row`)을 보이는 자리로 올린다. 목록을 다시 읽을 때는 움직이지 않는다 */
export function useTargetRow(id: string | undefined, ready: boolean, block: 'center' | 'start' = 'center'): void {
  React.useEffect(() => {
    if (id && ready) document.querySelector(`[data-row="${CSS.escape(id)}"]`)?.scrollIntoView({ block })
  }, [id, ready, block])
}
