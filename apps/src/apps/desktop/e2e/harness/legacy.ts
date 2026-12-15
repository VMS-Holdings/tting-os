// 옛 방식: 꼬리 호출 자리의 parent.postMessage (WebKit 이 source 를 셸 창으로 잡을 수 있다)
const post = (m: unknown) => parent.postMessage(m, '*')
post({ kind: 'legacy', name: new URLSearchParams(location.search).get('name') })
