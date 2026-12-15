// 셸 ↔ 보기 칸 postMessage. WebKit 은 엄격 모드 꼬리 호출로 호출자 프레임이 사라지면 MessageEvent.source 를
// postMessage 함수가 속한 창으로 정한다. 같은 출처 칸이면 받는 쪽 창이 되어 source 검사가 답을 버린다(TNG-5272).

/** 같은 출처면 보내는 창 자신의 postMessage 로, 다른 출처면 받는 창의 것으로 보낸다(다른 출처 창에는 빌려 쓸 수 없다) */
export function postTo(target: Window, msg: unknown, self: Window = window): void {
  const send: (this: Window, message: unknown, targetOrigin: string) => void = self.postMessage
  try {
    send.call(target, msg, '*')
  } catch {
    target.postMessage(msg, '*')
  }
}
