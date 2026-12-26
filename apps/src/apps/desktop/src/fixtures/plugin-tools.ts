// AI 가 쇼핑몰 플러그인의 도구로 일하다 승인을 기다리는 대화와 Run. 씨앗은 `?seed=plugin-tools` 에만 있다.
import type { ApprovalCardText } from '../api-types'
import { APPROVALS, push } from './chat-data'
import { PLUGIN_TOOLS, session, SESSIONS } from './data'

const step = (id: string, call: string, name: string, summary: string, minAgo: number) =>
  push(id, 'tool', `${name}: ${summary}`, { tool: { id: call, name, input: {}, parent: null, isError: false, done: true } }, minAgo)

function ask(id: string, title: string, says: string, reads: [string, string][], tool: string, input: object, card: Omit<ApprovalCardText, 'from'>, minAgo: number) {
  SESSIONS.push(session(id, 'app', null, title, 'claude-opus-5-5', 0, minAgo))
  push(id, 'user', title, {}, minAgo + 1)
  reads.forEach(([name, summary], i) => step(id, `${id}-${i}`, `mcp__plugin-shop__${name}`, summary, minAgo))
  push(id, 'assistant', says, {}, minAgo)
  APPROVALS.set(id, [{ request_id: `ap-${id}`, tool: `mcp__plugin-shop__${tool}`, input, description: card.title, card: { from: '쇼핑몰', ...card } }])
}

if (PLUGIN_TOOLS) {
  ask(
    'S3801',
    '어제 들어온 주문 송장 보내줘. CJ대한통운이고 번호는 6012-3344-5566, 6012-3344-5567 이야',
    '보내지 않은 주문이 두 건이에요. 주문 순서대로 송장번호를 넣었어요.',
    [['shop_orders', 'step: ship · 2 of 2 order lines']],
    'edit_shop_order',
    { action: 'send_track', lines: [{ id: '#20421-1', courier: 'cj', track: '601233445566' }, { id: '#20431-1', courier: 'cj', track: '601233445567' }] },
    {
      title: '송장 2건을 쇼핑몰로 보낼까요?',
      rows: [
        { label: '쇼핑몰', value: 'Shopify' },
        { label: '주문', value: '#20421 접이식 우산 검정 1개 · CJ대한통운 6012-3344-5566\n#20431 접이식 우산 네이비 2개 · CJ대한통운 6012-3344-5567' },
        { label: '보내면', value: '구매자에게 배송 안내가 나가요' },
      ],
    },
    3,
  )
  ask(
    'S3802',
    '접이식 우산 남는 게 너무 적은데 14,900원으로 올려줘',
    '지금은 개당 2,140원이 남아요. 14,900원이면 3,860원이 남아요.',
    [['shop_listings', '접이식 우산 · 1 of 1 listings']],
    'edit_shop_listing',
    { action: 'price', id: 'P000117', price: 14900 },
    {
      title: '판매가를 바꿔 쇼핑몰로 보낼까요?',
      rows: [
        { label: '상품', value: '접이식 우산 (P000117)' },
        { label: '쇼핑몰', value: 'Shopify' },
        { label: '판매가', value: '12,900원 → 14,900원' },
        { label: '개당 순이익', value: '2,140원 → 3,860원' },
      ],
    },
    12,
  )
  ask(
    'S3803',
    '오늘 발주할 거 정리해서 발주까지 해줘',
    '발주할 주문이 세 건이고 공급처는 모두 도매꾹이에요.',
    [['shop_buys', 'state: buy · 3 of 3 purchases']],
    'edit_shop_buy',
    { action: 'buy', ids: ['B-20261227-01', 'B-20261227-02', 'B-20261227-03'] },
    {
      title: '3건을 발주함으로 바꾸고 발주서를 만들까요?',
      rows: [
        { label: '공급처', value: '도매꾹' },
        { label: '상품', value: '접이식 우산 검정 2개\n실리콘 주걱 1개' },
        { label: '합계', value: '18,300원' },
        { label: '발주서', value: '구매자 2명의 이름, 전화번호, 주소가 들어가요' },
      ],
    },
    25,
  )
  ask(
    'S3804',
    '배송 언제 오냐는 문의에 답 보내줘',
    '#20391 주문은 어제 출고됐어요. 답을 이렇게 썼어요.',
    [
      ['shop_inquiries', 'kind: delivery · 1 of 1 inquiries'],
      ['shop_orders', '#20391 · 1 of 1 order lines'],
    ],
    'edit_shop_inquiry',
    { action: 'send', id: 'Q-208', text: '안녕하세요. 주문하신 접이식 우산은 어제 출고되어 내일 도착할 예정이에요. 운송장은 CJ대한통운 6012-3344-5501 입니다.' },
    {
      title: '구매자에게 답을 보낼까요?',
      rows: [
        { label: '받는 사람', value: '김** · 채널톡' },
        { label: '문의', value: '우산 언제 오나요?' },
        { label: '답', value: '안녕하세요. 주문하신 접이식 우산은 어제 출고되어 내일 도착할 예정이에요. 운송장은 CJ대한통운 6012-3344-5501 입니다.' },
      ],
    },
    40,
  )
}
