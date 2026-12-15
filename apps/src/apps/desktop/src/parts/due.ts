// 기한을 빨리 고르는 날짜들
type DueChoice = 'today' | 'tomorrow' | 'friday' | 'monday'

/** 오늘 · 내일 · 이번 주 금요일 · 다음 주 월요일 (같은 날은 앞의 것만) */
export function dueChoices(now = new Date()): { id: DueChoice; date: string }[] {
  const at = (offset: number) => {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() + offset)
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
  }
  const dow = now.getDay()
  const all: [DueChoice, number][] = [
    ['today', 0],
    ['tomorrow', 1],
    ['friday', (5 - dow + 7) % 7],
    ['monday', (1 - dow + 7) % 7 || 7],
  ]
  return all.filter(([, n], i) => all.findIndex(([, m]) => m === n) === i).map(([id, n]) => ({ id, date: at(n) }))
}
