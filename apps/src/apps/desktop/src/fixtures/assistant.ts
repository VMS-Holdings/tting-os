// AI 비서: 비서가 연 대화도 일반 대화다. 고정 자료의 대화에 그대로 얹는다.
import chat from './chat'
import type { Handlers } from './types'

export default {
  'assistant.send': ({ session, text }) => {
    const id = session ?? chat['chat.create']({}).id
    chat['chat.send']({ session: id, text, files: [] })
    return { session: id }
  },
  'assistant.screen': () => ({ ok: true }),
} satisfies Handlers
