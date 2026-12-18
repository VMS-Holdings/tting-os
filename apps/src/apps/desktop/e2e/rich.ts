// 마크다운 입력칸(TipTap) 시험 도우미.
import type { Locator } from '@playwright/test'

/** 글이 든 입력칸의 글을 바꾼다. fill 만 쓰면 편집기가 포커스를 받으며 커서를 되돌려, 새 글이 옛 글 뒤에 붙는 일이 있다 */
export async function refill(input: Locator, text: string): Promise<void> {
  await input.press('Meta+a')
  await input.fill(text)
}
