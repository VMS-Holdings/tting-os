// 메일 주소 글 ↔ 목록. 검사는 서버가 한다.
import type { MailAddr } from '../../api-types'

/** 쉼표 · 세미콜론 · 줄바꿈으로 나눈다. 따옴표 안의 쉼표(`"Lee, J" <j@x.com>`)는 이름이다 */
export function splitAddresses(text: string): string[] {
  const parts = text.match(/(?:"[^"]*"|[^,;\n"])+/g) ?? []
  return parts.map((p) => p.trim()).filter(Boolean)
}

export function addressText(a: MailAddr): string {
  if (!a.name) return a.email
  return /[,;"]/.test(a.name) ? `"${a.name.replaceAll('"', '')}" <${a.email}>` : `${a.name} <${a.email}>`
}

export const addressLine = (list: MailAddr[]): string => list.map(addressText).join(', ')

/** 목록에 보일 짧은 이름 */
export const people = (list: MailAddr[]): string => list.map((a) => a.name ?? a.email).join(', ')
