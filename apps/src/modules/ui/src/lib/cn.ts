// 클래스 합치기. 글자 크기 이름(text-body 등)을 색과 섞지 않도록 tailwind-merge 에 알려 준다.
import { type ClassValue, clsx } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

const merge = extendTailwindMerge({
  extend: {
    classGroups: {
      'font-size': [{ text: ['body', 'sub', 'meta', 'min', 'm-large', 'm-title', 'm-body', 'm-sub', 'm-meta'] }],
    },
  },
})

export function cn(...inputs: ClassValue[]): string {
  return merge(clsx(inputs))
}
