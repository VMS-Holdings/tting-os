// 폴더 이모지 고르기에 보이는 묶음. 여기 없는 것은 입력칸에 직접 넣는다.
export const EMOJI: readonly string[] = [
  '📁', '📂', '🗂️', '📦', '🎯', '📖', '🏃', '🚩', '⭐', '🔥', '💡', '✅',
  '🐞', '🔧', '🛠️', '⚙️', '🧪', '🚀', '🔒', '🔑', '🧩', '🧱', '🖥️', '📱',
  '🌐', '☁️', '🗄️', '💾', '📊', '📈', '📉', '💰', '🧾', '💳', '🛒', '🏷️',
  '✏️', '📝', '📌', '📎', '🗓️', '⏰', '📣', '💬', '✉️', '📥', '📤', '🔔',
  '🎨', '🖼️', '🎬', '🎵', '📷', '🔍', '🧭', '🗺️', '🏠', '🏢', '🤝', '👥',
  '🌱', '🌙', '☀️', '❄️', '🍀', '🐳', '🦊', '🐙', '❤️', '💜', '💙', '💚',
]

const segmenter = typeof Intl.Segmenter === 'function' ? new Intl.Segmenter(undefined, { granularity: 'grapheme' }) : null

/** 입력한 글의 첫 글자 하나 (이모지 한 개) */
export function firstGlyph(text: string): string {
  const s = text.trim()
  if (!s) return ''
  return segmenter ? (segmenter.segment(s)[Symbol.iterator]().next().value?.segment ?? '') : (Array.from(s)[0] ?? '')
}
